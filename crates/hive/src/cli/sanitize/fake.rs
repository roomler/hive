//! A daemon of a test, which answers on a port of this machine by what the test says for each target. A command that finds the
//! daemon of its home by itself is tested over it.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;

use hive_api::contract::MAJOR;
use hive_api::contract::door::{ApiFile, Token};
use hive_api::contract::live::EventItem;
use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
use hive_core::actor::Actor;
use hive_core::id::{NodeId, PersonId, RANDOM_BYTES};
use serde_json::json;

use crate::cli::look::fake::page;
use crate::sanitizer::allowed::AllowKey;
use crate::sanitizer::consent::{Asking, Entry, Spent};

/// A daemon of `home` that answers a request for a target with the status and the body that `by` gives for it, for as long as
/// the test runs.
pub(crate) fn daemon(home: &Path, by: impl Fn(&str) -> (u16, String) + Send + 'static) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let file = ApiFile {
        api: MAJOR,
        port: listener.local_addr().expect("its address").port(),
        token: Token::from_bytes([7; 32]),
        proof: ProofKey::from_bytes([8; 32]),
    };
    crate::daemon::home::write_api_file(home, &file).expect("api.json");
    std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            let lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let head: Vec<String> = lines.take_while(|line| !line.is_empty()).collect();
            let target = head.first().and_then(|line| line.split(' ').nth(1));
            let mut fields = head.iter().filter_map(|line| line.split_once(": "));
            let nonce = fields.find(|(name, _)| name.eq_ignore_ascii_case(NONCE));
            let nonce = nonce.and_then(|(_, nonce)| Nonce::read(nonce));
            let (Some(target), Some(nonce)) = (target, nonce) else {
                continue;
            };
            let (status, body) = by(target);
            let _ = write!(
                stream,
                "HTTP/1.1 {status} Said\r\n{PROOF}: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                file.proof.prove(&nonce),
                body.len()
            );
        }
    });
}

/// The page of the log with a yes of the person to `entry`, by the key of `home`.
pub(crate) fn a_yes_to(home: &Path, entry: Entry) -> String {
    let at = entry.at();
    let key = AllowKey::of(home).expect("it reads").expect("a key");
    let asking = Asking::of(entry, &key, &Spent::default());
    let person = PersonId::new(at, [3; RANDOM_BYTES]);
    let node = NodeId::new(at, [2; RANDOM_BYTES]);
    let event = asking.given((Actor::Person { person }, at), node);
    let text = serde_json::value::to_raw_value(&event.expect("an event")).expect("its text");
    let item = EventItem::of("store.1".parse().expect("a cursor"), text, false);
    page(json!([item.expect("an item").0])).to_string()
}
