//! A relay between a client and the bus of a test, which hands on what each of them writes, and
//! puts one message of its own into what the bus says: a signal whose header has a field with a code
//! that D-Bus does not define. The specification asks a client to pass such a field over. The bus of
//! a test takes such fields out of what it hands on, and older ones and `dbus-broker` do not.

use std::io::{BufRead as _, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::thread;

/// The code of a field that D-Bus does not define.
const UNKNOWN: u8 = 200;

/// Relays the first client that connects to the socket `at` to the bus at `bus`. It listens once
/// this returns.
pub fn start(at: &Path, bus: &str) {
    let path = bus.strip_prefix("unix:path=").expect("a bus at a path");
    let path = path.split(',').next().expect("a path").to_owned();
    let listener = UnixListener::bind(at).expect("a socket of the test");
    thread::spawn(move || {
        let (client, _) = listener.accept().expect("a client");
        let bus = UnixStream::connect(path).expect("the bus of the test");
        let (mut asks, mut takes) = (client.try_clone().unwrap(), bus.try_clone().unwrap());
        thread::spawn(move || std::io::copy(&mut asks, &mut takes));
        // An end is one of the two closing, once the store of the test is dropped.
        let _ = answer(BufReader::new(bus), client);
    });
}

/// Hands on what the bus says, with the signal behind its first message, the answer to `Hello`.
fn answer(mut bus: BufReader<UnixStream>, mut client: UnixStream) -> std::io::Result<()> {
    // The bus answers the handshake in lines, none of which begins with the `l` of a message.
    while bus.fill_buf()?.first().is_some_and(|byte| *byte != b'l') {
        let mut line = Vec::new();
        bus.read_until(b'\n', &mut line)?;
        client.write_all(&line)?;
    }
    let mut first = vec![0; 16];
    bus.read_exact(&mut first)?;
    let number = |at: usize| u32::from_le_bytes(first[at..at + 4].try_into().unwrap()) as usize;
    let rest = number(12).next_multiple_of(8) + number(4);
    first.resize(16 + rest, 0);
    bus.read_exact(&mut first[16..])?;
    client.write_all(&first)?;
    client.write_all(&signal())?;
    std::io::copy(&mut bus, &mut client)?;
    Ok(())
}

/// A signal with no body and with a field that nobody knows.
fn signal() -> Vec<u8> {
    let mut fields = Vec::new();
    for (code, kind, text) in [
        (1, b'o', "/org/example"),
        (2, b's', "org.example.Test"),
        (3, b's', "Said"),
        (UNKNOWN, b's', "invented"),
    ] {
        fields.resize(fields.len().next_multiple_of(8), 0);
        fields.extend([code, 1, kind, 0]);
        fields.extend(u32::try_from(text.len()).unwrap().to_le_bytes());
        fields.extend(text.as_bytes());
        fields.push(0);
    }
    // Little-endian, a signal that asks for no answer, version 1 of the protocol.
    let mut message = vec![b'l', 4, 1, 1];
    for number in [0, 1, u32::try_from(fields.len()).unwrap()] {
        message.extend(number.to_le_bytes());
    }
    message.extend(fields);
    message.resize(message.len().next_multiple_of(8), 0);
    message
}
