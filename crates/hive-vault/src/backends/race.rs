//! Two writers that each find no key of the encrypted files and make one at once (decision T171),
//! as two threads over one folder and as two processes of this test over one folder: over a store
//! of the system, the store in memory for the threads and a stand-in kept in files for the
//! processes, over the key file, and one over each. A gate stops each writer before it makes its
//! key, once it made it, and once it holds the lock, and the test lets them go on in each order
//! that matters. No value is lost: each writer that lost removes the key that it made and keeps its
//! value under the key recorded first, or is refused and writes nothing, and each file names the
//! key recorded.

use std::io::{self, BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use hive_core::handle::Handle;

use super::file::{BOUND, FileStore, KEY_LINE, key_id};
use super::memory::MemoryStore;
use super::{Backend, BackendError, BackendKind, MOST, Secret};
use crate::folder::scratch::Scratch;
use crate::folder::{Files, Folder, PlainFiles};
use crate::handles::{EntryName, KeyId, Mark, VaultId};

/// How long the test waits for a writer to say that it reached a step, a channel timeout: far past
/// what a system takes to start a program.
const WAIT: Duration = Duration::from_secs(60);

/// The variable that tells [`writer`] what to write, in a process of its own.
const WRITER: &str = "HIVE_VAULT_KEY_RACE_WRITER";

/// The name of [`writer`] among the tests of the executable.
const PROGRAM: &str = "backends::race::writer";

/// The start of each line that a writer in a process of its own says.
const SAYS: &str = "race: ";

fn vault() -> VaultId {
    VaultId::of_bytes([71; VaultId::BYTES])
}

/// The entry of the value of the writer `name`.
fn entry(name: &str) -> EntryName {
    EntryName::new(
        &vault(),
        &Handle::try_from(format!("vault:race/{name}")).unwrap(),
        &Mark::of_bytes([9; Mark::BYTES]),
    )
}

/// The invented value of the writer `name`.
fn invented(name: &str) -> Vec<u8> {
    format!("an invented value of the writer {name}, 0123456789").into_bytes()
}

/// Where a writer stops.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// It found no key recorded and none made before, and is about to make one.
    Making,
    /// It made its key, and recorded nothing yet.
    Made,
    /// It holds the lock of the folder, to record its key.
    Locked,
}

impl Step {
    const ALL: [Self; 3] = [Self::Making, Self::Made, Self::Locked];

    fn word(self) -> &'static str {
        match self {
            Self::Making => "making",
            Self::Made => "made",
            Self::Locked => "locked",
        }
    }
}

/// Where a writer keeps its key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Keeper {
    /// The store of the system, which the writers share.
    Store,
    /// The key file, since no store of the system answers to this writer.
    KeyFile,
}

/// How a put of a writer ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Outcome {
    /// The value is kept.
    Kept,
    /// Refused, as another command held the lock while it would record its key.
    Busy,
    /// Refused, as the key recorded is in no place that this writer reads.
    Lost,
    /// Refused for another cause.
    Other,
}

impl Outcome {
    /// The outcome of an answer of a put, which says nothing of the words of an error.
    fn of(answer: &Result<(), BackendError>) -> Self {
        match answer {
            Ok(()) => Self::Kept,
            Err(BackendError::Failed(why))
                if why.contains("another command changes the vault now") =>
            {
                Self::Busy
            }
            Err(BackendError::Failed(why)) if why.contains("is missing from the key file") => {
                Self::Lost
            }
            Err(_) => Self::Other,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Kept => "kept",
            Self::Busy => "busy",
            Self::Lost => "lost",
            Self::Other => "other",
        }
    }

    fn of_word(word: &str) -> Option<Self> {
        [Self::Kept, Self::Busy, Self::Lost, Self::Other]
            .into_iter()
            .find(|outcome| outcome.word() == word)
    }
}

/// The steps at which a writer stops, each once, and how it waits there for the test.
struct Gate {
    steps: Vec<Step>,
    passed: Mutex<Vec<Step>>,
    wait: Box<dyn Fn(Step) + Send + Sync>,
}

impl Gate {
    /// Stops at `step`, where the test stops this writer there and it did not stop there yet.
    fn at(&self, step: Step) {
        if !self.steps.contains(&step) {
            return;
        }
        {
            let mut passed = self.passed.lock().unwrap();
            if passed.contains(&step) {
                return;
            }
            passed.push(step);
        }
        (self.wait)(step);
    }
}

/// A store of the system of one writer over the store that the writers share: it stops before it
/// keeps a key of the encrypted files, and once it gave back the key that this writer kept.
struct GatedStore {
    shared: Arc<dyn Backend>,
    gate: Arc<Gate>,
    made: Mutex<Option<String>>,
}

impl Backend for GatedStore {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        self.shared.most()
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        if entry.keeps_the_file_key() {
            self.gate.at(Step::Making);
            *self.made.lock().unwrap() = Some(entry.text());
        }
        self.shared.put(entry, value)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        let got = self.shared.get(entry);
        let made = self
            .made
            .lock()
            .unwrap()
            .take_if(|made| *made == entry.text());
        if made.is_some() {
            self.gate.at(Step::Made);
        }
        got
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        self.shared.remove(entry)
    }
}

/// The plain files of one writer: they stop before the key file is made, once it is made, and
/// before the writer records its key under the lock, as it makes `key.json`.
struct GatedFiles {
    gate: Arc<Gate>,
}

impl Files for GatedFiles {
    fn folder(&self, path: &Path) -> io::Result<()> {
        PlainFiles.folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        PlainFiles.write(path, bytes)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if path.ends_with("key.json") {
            self.gate.at(Step::Locked);
        }
        let key_file = path.ends_with("key.txt");
        if key_file {
            self.gate.at(Step::Making);
        }
        let created = PlainFiles.create(path, bytes);
        if key_file && created.is_ok() {
            self.gate.at(Step::Made);
        }
        created
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        PlainFiles.read(path)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        PlainFiles.remove(path)
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        PlainFiles.list(folder)
    }
}

/// A stand-in for a store of the system that two processes share: each entry a file of a folder,
/// named by its account, written whole beside its place and moved onto it.
struct FolderStore {
    folder: PathBuf,
}

impl FolderStore {
    fn path(&self, entry: &EntryName) -> PathBuf {
        self.folder.join(entry.account().replace([':', '/'], "_"))
    }

    /// The accounts of the entries that it holds, in order.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.folder)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .filter(|name| !name.ends_with(".new"))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

impl Backend for FolderStore {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        static WRITES: AtomicU64 = AtomicU64::new(0);
        let failed = |error: io::Error| BackendError::Failed(error.to_string());
        std::fs::create_dir_all(&self.folder).map_err(failed)?;
        let path = self.path(entry);
        let beside = path.with_extension(format!(
            "{}-{}.new",
            std::process::id(),
            WRITES.fetch_add(1, Ordering::Relaxed)
        ));
        value
            .expose(|bytes| std::fs::write(&beside, bytes))
            .map_err(failed)?;
        std::fs::rename(&beside, &path).map_err(failed)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        match std::fs::read(self.path(entry)) {
            Ok(bytes) => Ok(Secret::new(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(BackendError::Missing),
            Err(error) => Err(BackendError::Failed(error.to_string())),
        }
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        match std::fs::remove_file(self.path(entry)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(BackendError::Failed(error.to_string()))
            }
            _ => Ok(()),
        }
    }
}

/// The encrypted file of one writer over the folder `folder`, which keeps its key in `shared`
/// through `gate`, or in the key file.
fn writer_store(
    folder: &Folder,
    shared: &Arc<dyn Backend>,
    keeper: Keeper,
    gate: &Arc<Gate>,
) -> FileStore {
    let files = Arc::new(GatedFiles {
        gate: Arc::clone(gate),
    });
    let store = FileStore::new(folder.clone(), files);
    match keeper {
        Keeper::Store => store.keeping_its_key_in(
            Ok(Arc::new(GatedStore {
                shared: Arc::clone(shared),
                gate: Arc::clone(gate),
                made: Mutex::new(None),
            })),
            &vault(),
        ),
        Keeper::KeyFile => store.keeping_its_key_in(
            Err(BackendError::Unavailable(
                "no store of the system answers to this writer".to_owned(),
            )),
            &vault(),
        ),
    }
}

/// A writer that the test runs, in a thread or in a process.
trait Writing {
    /// Waits until it says that it reached `step`.
    fn reaches(&mut self, step: Step);
    /// Lets it go on from its step.
    fn goes(&mut self);
    /// Waits until its put ended, and says how.
    fn ends(&mut self) -> Outcome;
}

/// A writer in a thread of this test.
struct InThread {
    name: &'static str,
    said: Receiver<Step>,
    go: Sender<()>,
    done: Option<JoinHandle<Outcome>>,
}

impl Writing for InThread {
    fn reaches(&mut self, step: Step) {
        assert_eq!(
            self.said.recv_timeout(WAIT),
            Ok(step),
            "the writer {} did not say within {WAIT:?} that it reached the step {}",
            self.name,
            step.word()
        );
    }

    fn goes(&mut self) {
        self.go.send(()).unwrap();
    }

    fn ends(&mut self) -> Outcome {
        self.done
            .take()
            .expect("a writer ends once")
            .join()
            .expect("the writer did not panic")
    }
}

/// Starts the writer `name` in a thread, which stops at `steps`.
fn in_thread(
    folder: &Folder,
    shared: &Arc<dyn Backend>,
    keeper: Keeper,
    name: &'static str,
    steps: &[Step],
) -> InThread {
    let (said, says) = mpsc::channel();
    let (go, goes) = mpsc::channel::<()>();
    let (said, goes) = (Mutex::new(said), Mutex::new(goes));
    let gate = Arc::new(Gate {
        steps: steps.to_vec(),
        passed: Mutex::new(Vec::new()),
        wait: Box::new(move |step| {
            said.lock().unwrap().send(step).unwrap();
            goes.lock()
                .unwrap()
                .recv_timeout(WAIT)
                .expect("the test lets the writer go within its wait");
        }),
    });
    let store = writer_store(folder, shared, keeper, &gate);
    let done = std::thread::spawn(move || {
        let answer = store.put(&entry(name), &Secret::new(invented(name)));
        Outcome::of(&answer)
    });
    InThread {
        name,
        said: says,
        go,
        done: Some(done),
    }
}

/// A writer in a process of its own: this test executable, which runs [`writer`] alone.
struct InProcess {
    name: &'static str,
    child: Child,
    input: ChildStdin,
    said: Receiver<String>,
}

impl InProcess {
    /// The next word that the writer says, or the end of its process.
    fn next(&mut self, waiting_for: &str) -> String {
        match self.said.recv_timeout(WAIT) {
            Ok(word) => word,
            Err(_) => {
                // The writer is ended by its own id, never by the name of its program.
                let _ = self.child.kill();
                let _ = self.child.wait();
                panic!(
                    "the writer {} did not say {waiting_for} within {WAIT:?}",
                    self.name
                );
            }
        }
    }
}

impl Writing for InProcess {
    fn reaches(&mut self, step: Step) {
        let word = self.next(step.word());
        if word != step.word() {
            let _ = self.child.kill();
            let _ = self.child.wait();
            panic!(
                "the writer {} said {word} where it reaches the step {}",
                self.name,
                step.word()
            );
        }
    }

    fn goes(&mut self) {
        writeln!(self.input, "go").unwrap();
        self.input.flush().unwrap();
    }

    fn ends(&mut self) -> Outcome {
        let word = self.next("how its put ended");
        let outcome = Outcome::of_word(&word);
        let status = self.child.wait().unwrap();
        assert!(status.success(), "the writer {} failed", self.name);
        outcome.unwrap_or_else(|| panic!("the writer {} said {word} at its end", self.name))
    }
}

/// Starts the writer `name` in a process of its own over the folder `folder` and the stand-in
/// store at `store`, which stops at `steps`.
fn in_process(
    folder: &Folder,
    store: &Path,
    keeper: Keeper,
    name: &'static str,
    steps: &[Step],
) -> InProcess {
    let steps: Vec<&str> = steps.iter().map(|step| step.word()).collect();
    let keeper = match keeper {
        Keeper::Store => "store",
        Keeper::KeyFile => "key-file",
    };
    let spec = format!(
        "{keeper}|{name}|{}|{}|{}",
        steps.join(","),
        folder.root().display(),
        store.display()
    );
    let mut child = Command::new(std::env::current_exe().expect("the test knows its program"))
        .args([PROGRAM, "--exact", "--ignored", "--nocapture", "--quiet"])
        .env(WRITER, spec)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|_| panic!("the writer does not start"));
    let input = child.stdin.take().expect("the writer's input");
    let output = BufReader::new(child.stdout.take().expect("the writer's output"));
    let (says, said) = mpsc::channel();
    std::thread::spawn(move || {
        for line in output.lines().map_while(Result::ok) {
            if let Some(word) = line.trim().strip_prefix(SAYS)
                && says.send(word.to_owned()).is_err()
            {
                return;
            }
        }
    });
    InProcess {
        name,
        child,
        input,
        said,
    }
}

/// The program of the tests of this module that writes in a process of its own: it does nothing
/// without its variable. It says each step that it reaches and waits for a line on its input, and
/// says at last how its put ended, never the words of an error.
#[test]
#[ignore = "a writer of the tests of block B29 that they start in a process of its own; it does nothing without its variable"]
fn writer() {
    let Some(spec) = std::env::var_os(WRITER) else {
        return;
    };
    let spec = spec.to_string_lossy().into_owned();
    let parts: Vec<&str> = spec.splitn(5, '|').collect();
    let [keeper, name, steps, folder, store] = parts[..] else {
        panic!("the variable of the writer has five parts");
    };
    let keeper = if keeper == "store" {
        Keeper::Store
    } else {
        Keeper::KeyFile
    };
    let steps: Vec<Step> = Step::ALL
        .into_iter()
        .filter(|step| steps.split(',').any(|word| word == step.word()))
        .collect();
    let gate = Arc::new(Gate {
        steps,
        passed: Mutex::new(Vec::new()),
        wait: Box::new(|step| {
            println!("{SAYS}{}", step.word());
            io::stdout().flush().unwrap();
            let mut line = String::new();
            io::stdin().read_line(&mut line).unwrap();
        }),
    });
    let shared: Arc<dyn Backend> = Arc::new(FolderStore {
        folder: PathBuf::from(store),
    });
    let file = writer_store(&Folder::at(PathBuf::from(folder)), &shared, keeper, &gate);
    let answer = file.put(&entry(name), &Secret::new(invented(name)));
    println!("{SAYS}{}", Outcome::of(&answer).word());
    io::stdout().flush().unwrap();
}

/// The id of the key that `key.json` of `folder` records.
fn recorded(folder: &Folder) -> KeyId {
    let text: serde_json::Value =
        serde_json::from_slice(&std::fs::read(folder.key_record()).unwrap()).unwrap();
    assert_eq!(text["version"], 1);
    KeyId::from_text(text["key"].as_str().unwrap()).unwrap()
}

/// The ids of the keys of the encrypted files that the accounts `names` of a store keep.
fn file_keys(names: &[String]) -> Vec<String> {
    names
        .iter()
        .filter(|name| name.starts_with(EntryName::FILE_KEY))
        .cloned()
        .collect()
}

/// What the writers left: the key recorded, which is the one of the key file where there is one
/// and else the one entry of a key that the store holds, whose accounts are `names`, and the value
/// of each writer of `kept`, which a reader of each place reads under it, and whose file names it
/// on its first line. A writer of `refused` wrote no file.
fn settled(
    folder: &Folder,
    shared: &Arc<dyn Backend>,
    names: &[String],
    kept: &[&str],
    refused: &[&str],
) -> KeyId {
    let id = recorded(folder);
    let keys = file_keys(names);
    match std::fs::read(folder.file_key()) {
        Ok(key) => {
            let identity = age::IdentityFile::from_buffer(key.as_slice()).unwrap();
            assert_eq!(identity.into_identities().unwrap().len(), 1);
            assert_eq!(
                keys,
                Vec::<String>::new(),
                "no key is in the store beside the key file"
            );
        }
        Err(_) => assert_eq!(
            keys,
            [EntryName::file_key(&vault(), id).account().to_owned()],
            "the store holds the key recorded and no other"
        ),
    }
    let readers = [
        FileStore::new(folder.clone(), Arc::new(PlainFiles))
            .keeping_its_key_in(Ok(Arc::clone(shared)), &vault()),
        FileStore::new(folder.clone(), Arc::new(PlainFiles)),
    ];
    for name in kept {
        let file = std::fs::read(entry(name).file(&folder.files())).unwrap();
        assert!(
            file.starts_with(format!("{KEY_LINE}{id}{BOUND}\n").as_bytes()),
            "the file of {name} names the key recorded"
        );
        for reader in &readers[..if folder.file_key().exists() { 2 } else { 1 }] {
            let value = reader
                .get(&entry(name))
                .map(|value| value.expose(<[u8]>::to_vec));
            assert!(
                value.as_deref() == Ok(invented(name).as_slice()),
                "the value of {name} reads under the key recorded"
            );
        }
    }
    for name in refused {
        assert!(!entry(name).file(&folder.files()).exists());
    }
    id
}

/// How a scenario starts a writer: in the folder, keeping its key in a place, by its name, stopping
/// at its steps.
type Start = dyn Fn(&Folder, Keeper, &'static str, &[Step]) -> Box<dyn Writing>;

/// The scenarios, for writers that `start` starts and a store whose accounts `names` gives.
struct Race<'a> {
    folder: Folder,
    shared: Arc<dyn Backend>,
    start: &'a Start,
    names: &'a dyn Fn() -> Vec<String>,
}

impl Race<'_> {
    /// Two writers of the store that each make a key, and record in the order `first`, `second`:
    /// the second removes its own key and keeps its value under the first's.
    fn both_make_in_the_store(&self, order: [&'static str; 2]) {
        let [first, second] = order;
        let steps = [Step::Making, Step::Made];
        let mut a = (self.start)(&self.folder, Keeper::Store, first, &steps);
        let mut b = (self.start)(&self.folder, Keeper::Store, second, &steps);
        a.reaches(Step::Making);
        b.reaches(Step::Making);
        a.goes();
        a.reaches(Step::Made);
        b.goes();
        b.reaches(Step::Made);
        let made = file_keys(&(self.names)());
        assert_eq!(made.len(), 2, "each writer made a key of its own");
        assert!(
            !self.folder.key_record().exists(),
            "and none recorded one yet"
        );
        a.goes();
        assert_eq!(a.ends(), Outcome::Kept);
        let id = recorded(&self.folder);
        b.goes();
        assert_eq!(
            b.ends(),
            Outcome::Kept,
            "the second keeps its value under the first's key"
        );
        assert_eq!(
            settled(
                &self.folder,
                &self.shared,
                &(self.names)(),
                &[first, second],
                &[]
            ),
            id,
            "the first to record wins"
        );
        let removed: Vec<&String> = made
            .iter()
            .filter(|name| !(self.names)().contains(name))
            .collect();
        assert_eq!(
            removed.len(),
            1,
            "the writer that lost removed the key that it made"
        );
    }

    /// A writer that finds the lock held by the other records nothing, removes the key that it
    /// made in the store, and is refused; the other keeps its value.
    fn one_finds_the_lock_held(&self) {
        let mut a = (self.start)(
            &self.folder,
            Keeper::Store,
            "holder",
            &[Step::Making, Step::Made, Step::Locked],
        );
        let mut b = (self.start)(
            &self.folder,
            Keeper::Store,
            "refused",
            &[Step::Making, Step::Made],
        );
        a.reaches(Step::Making);
        b.reaches(Step::Making);
        a.goes();
        a.reaches(Step::Made);
        b.goes();
        b.reaches(Step::Made);
        a.goes();
        a.reaches(Step::Locked);
        b.goes();
        assert_eq!(b.ends(), Outcome::Busy);
        assert_eq!(
            file_keys(&(self.names)()).len(),
            1,
            "the writer that was refused removed the key that it made"
        );
        a.goes();
        assert_eq!(a.ends(), Outcome::Kept);
        settled(
            &self.folder,
            &self.shared,
            &(self.names)(),
            &["holder"],
            &["refused"],
        );
    }

    /// Two writers of the key file: the second finds the first's key file, takes it and records
    /// it, and both values are kept under it.
    fn both_take_the_key_file(&self) {
        let mut a = (self.start)(
            &self.folder,
            Keeper::KeyFile,
            "maker",
            &[Step::Making, Step::Made],
        );
        let mut b = (self.start)(&self.folder, Keeper::KeyFile, "taker", &[Step::Making]);
        a.reaches(Step::Making);
        b.reaches(Step::Making);
        a.goes();
        a.reaches(Step::Made);
        b.goes();
        assert_eq!(b.ends(), Outcome::Kept);
        a.goes();
        assert_eq!(a.ends(), Outcome::Kept);
        let id = settled(
            &self.folder,
            &self.shared,
            &(self.names)(),
            &["maker", "taker"],
            &[],
        );
        let key = std::fs::read(self.folder.file_key()).unwrap();
        let identity = std::str::from_utf8(&key)
            .unwrap()
            .lines()
            .find(|line| line.starts_with("AGE-SECRET-KEY-1"))
            .unwrap()
            .parse::<age::x25519::Identity>()
            .unwrap();
        assert_eq!(key_id(&identity), id);
    }

    /// A writer of the store and a writer of the key file each make a key. Where the key file is
    /// recorded first, the writer of the store removes its key and keeps its value under the key
    /// file; where the store's key is recorded first, the writer of the key file removes the key
    /// file, finds the key recorded in no place that it reads, and is refused.
    fn one_of_each(&self, key_file_first: bool) {
        let steps = [Step::Making, Step::Made];
        let mut store = (self.start)(&self.folder, Keeper::Store, "in-store", &steps);
        let mut file = (self.start)(&self.folder, Keeper::KeyFile, "in-file", &steps);
        store.reaches(Step::Making);
        file.reaches(Step::Making);
        store.goes();
        store.reaches(Step::Made);
        file.goes();
        file.reaches(Step::Made);
        if key_file_first {
            file.goes();
            assert_eq!(file.ends(), Outcome::Kept);
            store.goes();
            assert_eq!(store.ends(), Outcome::Kept);
            settled(
                &self.folder,
                &self.shared,
                &(self.names)(),
                &["in-file", "in-store"],
                &[],
            );
        } else {
            store.goes();
            assert_eq!(store.ends(), Outcome::Kept);
            file.goes();
            assert_eq!(file.ends(), Outcome::Lost);
            assert!(
                !self.folder.file_key().exists(),
                "the key file that lost is removed"
            );
            settled(
                &self.folder,
                &self.shared,
                &(self.names)(),
                &["in-store"],
                &["in-file"],
            );
        }
    }
}

/// The scenarios over threads, each in a folder and a store of its own.
fn threads(test: &str, play: impl Fn(&Race<'_>)) {
    let scratch = Scratch::new(test);
    let memory = Arc::new(MemoryStore::new(MOST));
    let shared: Arc<dyn Backend> = memory.clone();
    let start_shared = Arc::clone(&shared);
    let start = move |folder: &Folder, keeper, name, steps: &[Step]| {
        Box::new(in_thread(folder, &start_shared, keeper, name, steps)) as Box<dyn Writing>
    };
    let names = move || memory.names().iter().map(|name| account_of(name)).collect();
    play(&Race {
        folder: scratch.folder(),
        shared,
        start: &start,
        names: &names,
    });
}

/// The account of the whole name of an entry.
fn account_of(text: &str) -> String {
    text.rsplit('/').next().unwrap_or_default().to_owned()
}

/// The scenarios over processes, each in a folder and a stand-in store of its own.
fn processes(test: &str, play: impl Fn(&Race<'_>)) {
    let scratch = Scratch::new(test);
    let store = scratch.path().join("store");
    let shared: Arc<dyn Backend> = Arc::new(FolderStore {
        folder: store.clone(),
    });
    let at = store.clone();
    let start = move |folder: &Folder, keeper, name, steps: &[Step]| {
        Box::new(in_process(folder, &at, keeper, name, steps)) as Box<dyn Writing>
    };
    let names = move || {
        FolderStore {
            folder: store.clone(),
        }
        .names()
    };
    play(&Race {
        folder: scratch.folder(),
        shared,
        start: &start,
        names: &names,
    });
}

#[test]
fn two_threads_that_each_make_a_key_in_the_store_keep_both_values_under_the_key_recorded_first() {
    threads("race-threads-a-first", |race| {
        race.both_make_in_the_store(["a", "b"])
    });
    threads("race-threads-b-first", |race| {
        race.both_make_in_the_store(["b", "a"])
    });
}

#[test]
fn a_thread_that_finds_the_lock_held_records_nothing_and_removes_the_key_that_it_made() {
    threads("race-threads-busy", |race| race.one_finds_the_lock_held());
}

#[test]
fn two_threads_of_the_key_file_take_the_one_key_file() {
    threads("race-threads-file", |race| race.both_take_the_key_file());
}

#[test]
fn a_thread_of_the_store_and_a_thread_of_the_key_file_lose_no_value() {
    threads("race-threads-mixed-file", |race| race.one_of_each(true));
    threads("race-threads-mixed-store", |race| race.one_of_each(false));
}

#[test]
fn two_processes_that_each_make_a_key_in_the_store_keep_both_values_under_the_key_recorded_first() {
    processes("race-processes-a-first", |race| {
        race.both_make_in_the_store(["a", "b"])
    });
    processes("race-processes-b-first", |race| {
        race.both_make_in_the_store(["b", "a"])
    });
}

#[test]
fn a_process_that_finds_the_lock_held_records_nothing_and_removes_the_key_that_it_made() {
    processes("race-processes-busy", |race| race.one_finds_the_lock_held());
}

#[test]
fn two_processes_of_the_key_file_take_the_one_key_file() {
    processes("race-processes-file", |race| race.both_take_the_key_file());
}

#[test]
fn a_process_of_the_store_and_a_process_of_the_key_file_lose_no_value() {
    processes("race-processes-mixed-file", |race| race.one_of_each(true));
    processes("race-processes-mixed-store", |race| race.one_of_each(false));
}
