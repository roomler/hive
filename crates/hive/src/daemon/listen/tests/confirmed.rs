//! A confirmation of the standing rules that takes a folder from a project, over the socket: the disk is asked for that folder before
//! the hub takes the request (`placing/laid.rs`), and nobody else waits for it.

use std::sync::atomic::AtomicBool;

use hive_api::contract::inbox::DeclaredRules;
use hive_api::contract::views::One;
use hive_core::place::links::Stands;
use hive_core::place::{Folder, System};
use hive_store::ingest::places::{Disk, Resolution, Resolve};

use super::*;
use crate::daemon::hub::inboxed::folders::a_folder_that_falls;
use crate::daemon::inbox::serve::CONFIRMS;
use crate::daemon::sources::Hand;

/// The disk of this node, whose next answer waits where a test says so.
struct Hangs {
    next: AtomicBool,
    began: Mutex<mpsc::Sender<()>>,
    goes: Mutex<mpsc::Receiver<()>>,
}

impl Hangs {
    /// Waits where this is the answer that the test holds up.
    fn waits(&self) {
        if self.next.swap(false, Ordering::SeqCst) {
            let _ = lock(&self.began).send(());
            let _ = lock(&self.goes).recv_timeout(WAIT);
        }
    }
}

impl Resolve for Hangs {
    fn system(&self) -> System {
        Disk.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        self.waits();
        Disk.resolve(folder)
    }

    fn resolve_where(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        self.waits();
        Disk.resolve_where(folder, may)
    }

    fn stands(&self, path: &str) -> Stands {
        self.waits();
        Disk.stands(path)
    }
}

/// While the disk says nothing of the folder, a hook of another session is answered. Where it says nothing in time, nothing is
/// confirmed, and the same confirmation is taken once it does.
#[test]
fn the_folders_of_a_confirmation_are_asked_for_before_it_and_hold_up_no_hook() {
    const WHERE: &str = "read_ahead in crates/hive/src/daemon/listen.rs";
    let over = OverHttp::without_scans("http-falls");
    let (_folders, [with, without]) = a_folder_that_falls("http-falls-of");
    let ((began, begins), (go, goes)) = (mpsc::channel(), mpsc::channel());
    let disk = Arc::new(Hangs {
        next: AtomicBool::new(false),
        began: Mutex::new(began),
        goes: Mutex::new(goes),
    });
    let time_is_over = Hand::default();
    {
        let mut hub = lock(&over.hub);
        hub.steers();
        hub.resolve_on(disk.clone());
        hub.reads_ahead_until(time_is_over.clone());
        hub.define_standing(with);
    }
    let shown = || -> DeclaredRules {
        let asked = asking_with(
            over.port,
            &over.token,
            ("GET", "/v1/inbox/rules/declared", ""),
            "",
        );
        let answer = rest_of(&asked).expect("the declared rules are answered");
        let answer = String::from_utf8_lossy(&answer).into_owned();
        let (_, body) = answer.split_once("\r\n\r\n").expect("a body");
        let one: One<DeclaredRules> = serde_json::from_str(body).expect("the declared rules");
        one.item
    };
    let confirms = |n: u8| {
        let request = shown().confirmation().expect("they can be confirmed");
        let body = serde_json::to_string(&request).expect("a request");
        let id = format!("Hive-Command: 019af463-8f9b-7001-8203-0405060708{n:02}\r\n");
        let of = ("POST", CONFIRMS.1, body.as_str());
        asking_with(over.port, &over.token, of, &id)
    };
    let answer = |asked: &TcpStream| {
        let answer = rest_of(asked).expect("the confirmation is answered");
        String::from_utf8_lossy(&answer).into_owned()
    };
    let first = answer(&confirms(1));
    assert!(
        first.starts_with("HTTP/1.1 202"),
        "no folder falls: {first}"
    );

    lock(&over.hub).define_standing(without);
    assert!(comes(|| !shown().falls.is_empty()), "the premise");
    disk.next.store(true, Ordering::SeqCst);
    let asked = confirms(2);
    assert_eq!(
        begins.recv_timeout(WAIT),
        Ok(()),
        "the disk is asked: {WHERE}"
    );
    let beside = over.hook(&over.token, &session_start("beside"), "");
    rest_of(&beside).expect("a hook is answered meanwhile");
    // No confirmation is taken while a session lives whose process the daemon does not know.
    let ended = over.hook(&over.token, &session_end("beside"), "");
    rest_of(&ended).expect("the end of the session is taken");
    time_is_over.pass();
    let late = answer(&asked);
    assert!(late.contains("did not say in time"), "{late}: {WHERE}");
    go.send(()).expect("the disk still waits");
    assert!(!shown().falls.is_empty(), "nothing was confirmed: {WHERE}");

    lock(&over.hub).reads_ahead_until(Hand::default());
    disk.next.store(true, Ordering::SeqCst);
    let asked = confirms(3);
    assert_eq!(
        begins.recv_timeout(WAIT),
        Ok(()),
        "the disk is asked: {WHERE}"
    );
    go.send(()).expect("the disk waits");
    let taken = answer(&asked);
    assert!(taken.starts_with("HTTP/1.1 202"), "{taken}: {WHERE}");
    assert!(
        comes(|| shown().falls.is_empty()),
        "it is confirmed: {WHERE}"
    );
    stop_serving(over.stop, &over.served);
}
