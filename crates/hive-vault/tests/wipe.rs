//! The wipe of a delivered value (decision T59 of the vault): no block of memory that the vault
//! gives back to the allocator while it delivers still holds the value, and none that it still
//! holds once it is dropped.
//!
//! The binary of this test runs under an allocator that, while it watches, searches every block
//! given back for the bytes of one value, and keeps the blocks that it gives out, so that it
//! searches those still held when the watch ends as well. It watches while a vault is opened, a
//! value is added, delivered by each of the three ways, handed over and dropped, and the vault
//! dropped. A copy that the vault made and did not wipe is such a block, given back or leaked. It
//! watches the token of a grant from its making to its drop.
//!
//! What it does not see, and the module doc of `deliver` says: a copy on the stack, unless a later
//! move carries it into a block, which is why the watch keeps its own copy of the value off the
//! stack (`holds`); the copy that a command keeps of its environment, which the standard library
//! frees without a wipe, the one block that the watch of the environment finds still held and lets
//! through; the copies that the standard library makes and frees when it starts the process, which
//! this test does not start; and the copies of the encrypted file of the vault, which this test
//! does not use.
//!
//! One test, so that no other test of the binary gives back blocks while it watches. Its files and
//! keys are its own, so that it needs no feature of the crate.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use hive_core::clock::{NoEntropy, SeededEntropy, SimulatedClock};
use hive_core::event::secret::Delivery;
use hive_core::handle::{Handle, Reach, Scope};
use hive_core::id::{AgentId, NodeId, PersonId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_testkit::canary::Canary;
use hive_vault::backends::{Backend, BackendError, BackendKind, MOST, Secret};
use hive_vault::deliver::{Ask, GrantToken, VariableName};
use hive_vault::folder::{Files, Keys};
use hive_vault::handles::EntryName;
use hive_vault::scope::{Line, Tree, UseOf};
use hive_vault::vault::{Add, Opening, Vault};

/// The allocator that watches the blocks given back, and those given out and still held.
#[allow(
    unsafe_code,
    reason = "an allocator of the test's own, the one way to see the blocks that the vault gives back"
)]
mod watch {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

    /// The longest value it searches for.
    const MOST: usize = 128;
    /// The blocks given out during a watch that it keeps, at most.
    const SLOTS: usize = 1 << 16;

    static NEEDLE: [AtomicU8; MOST] = [const { AtomicU8::new(0) }; MOST];
    static LEN: AtomicUsize = AtomicUsize::new(0);
    static WATCHING: AtomicBool = AtomicBool::new(false);
    static FOUND: AtomicUsize = AtomicUsize::new(0);
    static FULL: AtomicBool = AtomicBool::new(false);
    /// The blocks given out during the watch and not yet given back: the address, 0 where none
    /// was ever kept and [`GONE`] where one was given back, and the size.
    static BLOCKS: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
    static SIZES: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
    /// The mark of a slot whose block was given back, which a later block may take.
    const GONE: usize = usize::MAX;

    /// The allocator of the system, which searches each block given back while it watches.
    pub struct Watching;

    /// The first slot to try for the block at `at`.
    fn slot(at: usize) -> usize {
        (at >> 4).wrapping_mul(0x9e37_79b9) % SLOTS
    }

    /// Keeps the block at `at` of `size` bytes.
    fn keep(at: usize, size: usize) {
        let first = slot(at);
        for n in 0..SLOTS {
            let place = (first + n) % SLOTS;
            let was = BLOCKS[place].load(Ordering::SeqCst);
            if (was == 0 || was == GONE)
                && BLOCKS[place]
                    .compare_exchange(was, at, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                SIZES[place].store(size, Ordering::SeqCst);
                return;
            }
        }
        FULL.store(true, Ordering::SeqCst);
    }

    /// Lets the block at `at` go, where it is kept.
    fn forget(at: usize) {
        let first = slot(at);
        for n in 0..SLOTS {
            let place = (first + n) % SLOTS;
            match BLOCKS[place].load(Ordering::SeqCst) {
                0 => return,
                kept if kept == at => {
                    BLOCKS[place].store(GONE, Ordering::SeqCst);
                    return;
                }
                _ => {}
            }
        }
    }

    // SAFETY: each call is passed to the allocator of the system as it came. A block given back is
    // read, as the bytes of its layout, before it is given to the system, while it is still the
    // caller's to give. A block kept is read at the end of a watch only while it is still held,
    // as the table holds only blocks not yet given back.
    unsafe impl GlobalAlloc for Watching {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            // SAFETY: the layout is the caller's, as `GlobalAlloc::alloc` asks.
            let block = unsafe { System.alloc(layout) };
            if WATCHING.load(Ordering::SeqCst) && !block.is_null() {
                keep(block as usize, layout.size());
            }
            block
        }

        unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
            if WATCHING.load(Ordering::SeqCst) {
                // SAFETY: the block was allocated with this layout and is not yet given back, so
                // its bytes are readable.
                let bytes = unsafe { core::slice::from_raw_parts(block, layout.size()) };
                if holds(bytes) {
                    FOUND.fetch_add(1, Ordering::SeqCst);
                }
                forget(block as usize);
            }
            // SAFETY: the block and its layout are the caller's, as `GlobalAlloc::dealloc` asks.
            unsafe { System.dealloc(block, layout) }
        }
    }

    /// Whether `bytes` hold the value searched for. It reads the value where the watch keeps it
    /// and copies no byte of it. A copy on the stack, made here while the vault runs, stays in
    /// the stack below the frame of the vault; a later value of the vault that is built there and
    /// moved into a block, as an event into the list of a delivery, takes those bytes along in its
    /// padding and in the room of a variant that it does not hold, and the watch would find them
    /// in that block as if the vault had copied the value. Under Linux it did, in one of the three
    /// ways, while the watch copied the value into an array of its own here.
    fn holds(bytes: &[u8]) -> bool {
        let len = LEN.load(Ordering::SeqCst);
        if len == 0 || bytes.len() < len {
            return false;
        }
        bytes.windows(len).any(|window| {
            window
                .iter()
                .zip(&NEEDLE)
                .all(|(byte, needle)| *byte == needle.load(Ordering::Relaxed))
        })
    }

    /// Watches for `value` from now on.
    pub fn start(value: &[u8]) {
        assert!(value.len() <= MOST);
        for (to, from) in NEEDLE.iter().zip(value) {
            to.store(*from, Ordering::SeqCst);
        }
        LEN.store(value.len(), Ordering::SeqCst);
        FOUND.store(0, Ordering::SeqCst);
        FULL.store(false, Ordering::SeqCst);
        WATCHING.store(true, Ordering::SeqCst);
    }

    /// Stops watching, and says how many blocks given back held the value, and how many given
    /// out during the watch and still held hold it.
    pub fn stop() -> (usize, usize) {
        WATCHING.store(false, Ordering::SeqCst);
        assert!(
            !FULL.load(Ordering::SeqCst),
            "more blocks held than the watch keeps"
        );
        let mut held = 0;
        for (block, size) in BLOCKS.iter().zip(&SIZES) {
            let at = block.swap(0, Ordering::SeqCst);
            if at != 0 && at != GONE {
                // SAFETY: the block was given out during the watch and not given back, since a
                // block given back leaves the table. The binary runs one test, whose thread runs
                // this, and the harness's thread waits for it, so no block is given back now.
                let bytes = unsafe {
                    core::slice::from_raw_parts(at as *const u8, size.load(Ordering::SeqCst))
                };
                if holds(bytes) {
                    held += 1;
                }
            }
        }
        (FOUND.load(Ordering::SeqCst), held)
    }
}

#[global_allocator]
static ALLOCATOR: watch::Watching = watch::Watching;

/// The files of the test: plain files of the system, each written whole beside its place and
/// moved onto it.
struct Plain;

impl Files for Plain {
    fn folder(&self, path: &Path) -> io::Result<()> {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.create(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let beside = path.with_extension("new");
        std::fs::write(&beside, bytes)?;
        std::fs::rename(&beside, path)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if path.exists() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        self.write(path, bytes)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            done => done,
        }
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        match std::fs::read_dir(folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            entries => entries?
                .map(|entry| entry.map(|entry| entry.path()))
                .collect(),
        }
    }
}

/// Keys of the test, drawn from a seed: the same draws on every run, so that a second vault
/// opened as the first was makes the same token.
struct Counted(AtomicU64);

impl Keys for Counted {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), NoEntropy> {
        for byte in bytes {
            let n = self.0.fetch_add(1, Ordering::SeqCst);
            let mixed = n.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
            *byte = mixed.to_le_bytes()[3];
        }
        Ok(())
    }
}

/// A store in memory whose own copies are kept in values that wipe themselves.
#[derive(Default)]
struct Kept(Mutex<BTreeMap<String, Secret>>);

impl Backend for Kept {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        let kept = Secret::new(value.expose(<[u8]>::to_vec));
        self.0.lock().unwrap().insert(entry.text(), kept);
        Ok(())
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        let entries = self.0.lock().unwrap();
        let kept = entries.get(&entry.text()).ok_or(BackendError::Missing)?;
        Ok(Secret::new(kept.expose(<[u8]>::to_vec)))
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        self.0.lock().unwrap().remove(&entry.text());
        Ok(())
    }
}

/// A folder of the test's own under the temporary folder of the system, removed when it drops.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The add of `path` with `delivery`, for every project, role and node.
fn add(path: &str, delivery: Delivery) -> Add {
    Add {
        handle: Handle::try_from(format!("vault:{path}")).unwrap(),
        backend: None,
        delivery: Some(delivery),
        scope: Scope {
            projects: Reach::Every {},
            roles: Reach::Every {},
            nodes: Reach::Every {},
        },
    }
}

/// A vault of the test in the folder `name` of `scratch`, on `node`, with a store in memory and
/// the keys of seed 5.
fn open(scratch: &Scratch, name: &str, node: NodeId, at: Timestamp) -> Vault {
    Vault::open(Opening {
        folder: scratch.0.join(name),
        node,
        system: Ok(Box::new(Kept::default())),
        files: Arc::new(Plain),
        clock: Arc::new(SimulatedClock::new(at)),
        entropy: Arc::new(SeededEntropy::new(3)),
        keys: Arc::new(Counted(AtomicU64::new(5))),
    })
    .unwrap()
}

#[test]
fn no_block_that_the_vault_gives_back_or_keeps_holds_a_value_it_delivered() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("hive-vault-wipe-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&scratch.0);
    let at = Timestamp::from_unix_millis(1_800_000_000_000).unwrap();
    let node = NodeId::new(at, [1; 10]);
    let session = UseOf {
        node,
        tree: Tree {
            run: Some(RunId::new(at, [2; 10])),
            agent: Some(AgentId::new(at, [3; 10])),
            session: Some(SessionId::new(at, [4; 10])),
        },
        line: Line::default(),
        role: None,
        actor: None,
    };
    let of_hive = UseOf {
        tree: Tree::default(),
        actor: Some(hive_core::actor::Actor::Person {
            person: PersonId::new(at, [5; 10]),
        }),
        ..session.clone()
    };
    let canary = Canary::new(59, 3);
    let variable = VariableName::try_from("CANARY_KEY".to_owned()).unwrap();
    let helped = Handle::try_from("vault:acme/way-2".to_owned()).unwrap();

    // Each way out, one value each, in a vault of its own, watched from before the vault opens to
    // after it drops.
    for (n, delivery) in [Delivery::Environment, Delivery::Brokered, Delivery::Helper]
        .into_iter()
        .enumerate()
    {
        let value = &canary.values()[n];
        let added = add(&format!("acme/way-{n}"), delivery);
        let handle = added.handle.clone();
        let given = Secret::new(value.clone());
        let mut command = Command::new("a-program-of-the-test");
        watch::start(value);
        let vault = open(&scratch, &format!("vault-{n}"), node, at);
        vault.add(added, given).unwrap();
        match delivery {
            Delivery::Environment => {
                let ask = Ask {
                    handle,
                    variable: variable.clone(),
                };
                let delivered = vault.environment(&session, &[ask]).unwrap();
                let environment = delivered.after(|_| Ok::<(), ()>(())).unwrap().unwrap();
                environment.apply(&mut command);
            }
            Delivery::Brokered => {
                let delivered = vault.hold(&of_hive, &handle).unwrap();
                let held = delivered.after(|_| Ok::<(), ()>(())).unwrap().unwrap();
                drop(held);
            }
            Delivery::Helper => {
                let delivered = vault
                    .grant(&session, core::slice::from_ref(&handle))
                    .unwrap();
                let (_, token) = delivered.after(|_| Ok::<(), ()>(())).unwrap().unwrap();
                let admitted = vault.admit(&token, &handle).unwrap();
                assert_eq!(admitted.after(|_| Ok::<(), ()>(())).unwrap(), Some(()));
                drop(vault.helper(&handle).unwrap());
            }
        }
        drop(vault);
        let (given_back, held) = watch::stop();
        assert_eq!(
            given_back, 0,
            "blocks given back that held the value delivered by {delivery:?}"
        );
        // The command keeps its one copy of the environment, the standard library's, until it
        // drops; the launcher drops it once the process is started. Any other is the vault's.
        let commands = usize::from(delivery == Delivery::Environment);
        assert_eq!(
            held, commands,
            "blocks still held that hold the value delivered by {delivery:?}, beside the command's own copy"
        );
        assert_eq!(command.get_envs().count(), commands);
        drop(command);
    }

    // A launcher that builds the environment itself is handed the one copy there is, and wipes it.
    let value = &canary.values()[0];
    let added = add("acme/way-0", Delivery::Environment);
    let ask = Ask {
        handle: added.handle.clone(),
        variable: variable.clone(),
    };
    let given = Secret::new(value.clone());
    watch::start(value);
    let vault = open(&scratch, "vault-handed", node, at);
    vault.add(added, given).unwrap();
    let delivered = vault.environment(&session, &[ask]).unwrap();
    let environment = delivered.after(|_| Ok::<(), ()>(())).unwrap().unwrap();
    let handed = environment.hand(|_, text| Secret::new(text.into_bytes()));
    assert!(handed.len() == 1 && handed[0].expose(|bytes| bytes == value.as_slice()));
    drop(handed);
    drop(vault);
    assert_eq!(
        watch::stop(),
        (0, 0),
        "blocks given back or still held that hold a value that was handed over"
    );

    // The token of a grant is wiped as a value is, from its making. A first vault makes it; a
    // second, opened as the first was, makes the same one while the watch knows it already.
    let first = open(&scratch, "token-first", node, at);
    first
        .add(
            add("acme/way-2", Delivery::Helper),
            Secret::new(canary.values()[2].clone()),
        )
        .unwrap();
    let delivered = first
        .grant(&session, core::slice::from_ref(&helped))
        .unwrap();
    let (_, token) = delivered.after(|_| Ok::<(), ()>(())).unwrap().unwrap();
    let text = token.expose(|text| text.as_bytes().to_vec());
    drop(token);
    drop(first);
    let second = open(&scratch, "token-second", node, at);
    second
        .add(
            add("acme/way-2", Delivery::Helper),
            Secret::new(canary.values()[2].clone()),
        )
        .unwrap();
    let again = String::from_utf8(text.clone()).unwrap();
    watch::start(&text);
    let delivered = second
        .grant(&session, core::slice::from_ref(&helped))
        .unwrap();
    let (_, token) = delivered.after(|_| Ok::<(), ()>(())).unwrap().unwrap();
    assert!(token.expose(|made| made.as_bytes() == text.as_slice()));
    let given = GrantToken::from_text(again);
    drop(second.admit(&given, &helped));
    drop(given);
    drop(token);
    drop(second);
    assert_eq!(
        watch::stop(),
        (0, 0),
        "blocks given back or still held that hold the token"
    );
    drop(text);
    drop(canary);
}
