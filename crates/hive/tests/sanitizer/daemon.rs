//! A daemon on a home of its own, with the rules of the sanitizer in force over a vault of the test, and a
//! connection to it as the shim of a launched session holds one.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Duration;
use std::{fs, thread};

use hive::cli::hook::HARNESS_VERSION;
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::home::read_api_file;
use hive::daemon::hub::Given;
use hive::daemon::kept::keep_a_port_of_the_system;
use hive::daemon::launched::part::{KEPT, SESSIONS};
use hive::daemon::launching::OfThisHome;
use hive::daemon::listen::{Config, serve, start_given};
use hive::daemon::sources::{SystemClock, SystemEntropy};
use hive::enforce::NoSpawns;
use hive::rules::daemon::Rules;
use hive::rules::making::{Definitions, NoProfiles};
use hive::sanitizer::allowed::AllowKey;
use hive::sanitizer::guards::HomeGuards;
use hive::sanitizer::{Closed, Guarded, HomeSanitizer, Mark};
use hive_claude::versions::TESTED;
use hive_core::clock::Clock as _;
use hive_core::handle::Handle;
use hive_rules::sanitizer::rules::Guards;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use hive_vault::matcher::{Known, MatchKey, Matcher};
use tokio::sync::oneshot;

/// The most that a test waits for the daemon to start or to stop, and for one answer.
pub(crate) const WAIT: Duration = Duration::from_secs(60);

/// How often a test asks at the most where a busy machine lets no rule answer in time.
pub(crate) const AGAIN: usize = 50;

/// The sessions that the home of a test launched.
const LAUNCHED: usize = 16;

/// The harness's id of the `n`-th session that the home of a test launched, of [`LAUNCHED`].
pub(crate) fn launched(n: usize) -> String {
    format!("5b1e9c2d-7a40-4f3e-9d61-{n:012}")
}

/// Has `home` hold the folder of each session of [`launched`]. Its record is cut, so the daemon knows that it
/// launched the session and asks the rules by the newest version that Hive was tested with.
fn launches(home: &Path) -> OfThisHome {
    for n in 0..LAUNCHED {
        let folder = home.join(SESSIONS).join(launched(n));
        fs::create_dir_all(&folder).unwrap_or_else(|why| panic!("no folder of a session: {why}"));
        fs::write(folder.join(KEPT), "{").unwrap_or_else(|why| panic!("no record: {why}"));
    }
    OfThisHome::kept_in(home)
}

/// The handle of the `n`-th value of a vault of a test.
pub(crate) fn handle(n: usize) -> String {
    format!("vault:shop/planted-{n}")
}

/// A vault that guards the values of a test, and never changes.
struct Vault(Vec<Vec<u8>>);

impl Guarded for Vault {
    fn mark(&self) -> Mark {
        Mark::default()
    }

    fn matcher(&self) -> Result<Matcher, Closed> {
        let key = MatchKey::from_bytes([7; 32]);
        let mut known = Known::under(key.id());
        for (n, value) in self.0.iter().enumerate() {
            let handle = Handle::try_from(handle(n)).expect("a handle");
            let prints = Known::prints_of(&key, &handle, value).expect("a long value");
            known.put(&handle, prints);
        }
        Ok(Matcher::of(key, known))
    }

    fn keeps_a_short_one(&self) -> Result<bool, Closed> {
        Ok(false)
    }

    fn allow_key(&self) -> std::io::Result<Option<AllowKey>> {
        Ok(None)
    }
}

/// A daemon that serves on a thread of the test.
pub(crate) struct Serving {
    pub(crate) home: Home,
    stop: oneshot::Sender<()>,
    end: mpsc::Receiver<std::io::Result<()>>,
}

impl Serving {
    /// Starts the daemon on a home named after `test`, whose vault guards `values`.
    pub(crate) fn start(test: &str, values: Vec<Vec<u8>>) -> Self {
        let home = Home::new(test).unwrap_or_else(|why| panic!("a home: {why}"));
        let folder = home.folder();
        keep_a_port_of_the_system(folder, SystemClock.now())
            .unwrap_or_else(|why| panic!("a port is not kept: {why}"));
        let sanitizer = HomeSanitizer::over(Box::new(Vault(values)), Arc::new(SystemClock));
        // The vault is read before the daemon serves, so the first answer already goes by it.
        sanitizer.ready();
        assert_eq!(sanitizer.closed(), None);
        let guards = Arc::new(HomeGuards::new(sanitizer.clone()));
        let asked = Arc::clone(&guards) as Arc<dyn Guards>;
        let (rules, said) = Rules::start_guarded(
            folder,
            Ok(Definitions::default()),
            Arc::new(NoProfiles),
            false,
            Arc::new(NoSpawns),
            Some(asked),
        )
        .unwrap_or_else(|why| panic!("the asker does not start: {why}"));
        assert_eq!(said, Vec::<String>::new());
        let config = Config {
            home: folder.to_owned(),
            until_stdin_ends: false,
            detached: false,
            dev: None,
        };
        let started = start_given(
            &config,
            Arc::new(SystemClock),
            Arc::new(SystemEntropy),
            Diagnostics::new().0,
            Given {
                rules: Some(Arc::new(rules)),
                guard: Some(sanitizer),
                guards: Some(guards),
                launches: Some(Arc::new(launches(folder))),
                ..Given::default()
            },
        )
        .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
        let (stop, stops) = oneshot::channel::<()>();
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let served = serve(started, async move {
                let _ = stops.await;
            });
            let _ = ended.send(served);
        });
        Self { home, stop, end }
    }

    /// A kept connection to the daemon.
    pub(crate) fn kept(&self) -> Kept {
        let file = read_api_file(self.home.folder())
            .unwrap_or_else(|why| panic!("api.json is not read: {why}"));
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, file.port));
        Kept::open(address, file.token.as_str())
    }

    /// Stops the daemon, whose serving ends well, and gives its home.
    pub(crate) fn stop(self) -> Home {
        let _ = self.stop.send(());
        self.end
            .recv_timeout(WAIT)
            .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"))
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
        self.home
    }
}

/// What the harness reads of a hook.
pub(crate) struct Answered {
    pub(crate) status: u16,
    pub(crate) body: String,
    /// How long it took, by the kit's reader of the real clock.
    pub(crate) took: Duration,
}

/// A kept connection to the daemon.
pub(crate) struct Kept {
    stream: BufReader<TcpStream>,
    head: String,
}

impl Kept {
    fn open(address: SocketAddr, token: &str) -> Self {
        let stream =
            TcpStream::connect(address).unwrap_or_else(|why| panic!("no connection: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        stream.set_nodelay(true).expect("no delay");
        Self {
            stream: BufReader::new(stream),
            head: format!("Host: {address}\r\nAuthorization: Bearer {token}\r\n"),
        }
    }

    /// Posts the hook `body` as the shim of a launched session does, which states the version.
    pub(crate) fn post(&mut self, body: &str) -> Answered {
        let (_, version) = TESTED.last().expect("a version that was tested");
        self.posted(&format!("{HARNESS_VERSION}: {version}\r\n"), body)
    }

    /// Posts the hook `body` as that of a session does which the person started.
    pub(crate) fn post_by_hand(&mut self, body: &str) -> Answered {
        self.posted("", body)
    }

    fn posted(&mut self, states: &str, body: &str) -> Answered {
        let deadline = Deadline::after(WAIT);
        let length = body.len();
        let head = &self.head;
        let request = format!(
            "POST /hooks/claude-code HTTP/1.1\r\n{head}{states}Content-Type: application/json\r\nContent-Length: {length}\r\n\r\n{body}"
        );
        self.stream
            .get_mut()
            .write_all(request.as_bytes())
            .unwrap_or_else(|why| panic!("the request is not written: {why}"));
        let (mut status, mut length) = (None, 0);
        loop {
            let mut line = String::new();
            self.stream
                .read_line(&mut line)
                .unwrap_or_else(|why| panic!("no answer: {why}"));
            let line = line.trim_end().to_ascii_lowercase();
            if line.is_empty() {
                break;
            }
            if let Some(stated) = line.strip_prefix("content-length:") {
                length = stated.trim().parse().expect("a length");
            } else if status.is_none() {
                status = line
                    .split(' ')
                    .nth(1)
                    .and_then(|status| status.parse().ok());
            }
        }
        let mut body = vec![0; length];
        self.stream
            .read_exact(&mut body)
            .unwrap_or_else(|why| panic!("no body: {why}"));
        Answered {
            status: status.expect("a status"),
            body: String::from_utf8(body).expect("a body of text"),
            took: WAIT.saturating_sub(deadline.left()),
        }
    }
}
