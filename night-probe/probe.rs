//! A probe of the threads of the store and of the lock of the hub: never merged.
#![allow(missing_docs, clippy::all, clippy::pedantic, clippy::disallowed_methods, clippy::disallowed_types)]
use std::collections::BTreeMap;
use std::io::Write as _;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
struct Stat {
    n: u64,
    sum: u64,
    max: u64,
}
static STATS: Mutex<BTreeMap<String, Stat>> = Mutex::new(BTreeMap::new());
static DOING: Mutex<BTreeMap<u64, (String, String, Instant)>> = Mutex::new(BTreeMap::new());
static NEXT: AtomicU64 = AtomicU64::new(0);
pub static QUEUED: AtomicI64 = AtomicI64::new(0);
static BEGAN: OnceLock<Option<Instant>> = OnceLock::new();

fn on() -> bool {
    BEGAN
        .get_or_init(|| {
            let path = std::env::var_os("HIVE_PROBE_LOG")?;
            let file = std::fs::OpenOptions::new().create(true).append(true).open(path).ok()?;
            let began = Instant::now();
            std::thread::spawn(move || report(file, began));
            Some(began)
        })
        .is_some()
}

fn report(mut file: std::fs::File, began: Instant) {
    let mut turn = 0u64;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        turn += 1;
        let at = began.elapsed().as_secs();
        let queued = QUEUED.load(Ordering::Relaxed);
        let held: Vec<String> = DOING
            .lock()
            .unwrap()
            .values()
            .filter(|(kind, _, since)| kind != "w.idle" && since.elapsed() > Duration::from_secs(2))
            .map(|(kind, what, since)| format!("{kind} {what} {:.1}s", since.elapsed().as_secs_f64()))
            .collect();
        if !held.is_empty() {
            let _ = writeln!(file, "HELD {at} queued={queued} | {}", held.join(" | "));
        }
        if turn % 10 == 0 {
            let stats = std::mem::take(&mut *STATS.lock().unwrap());
            let said: Vec<String> = stats
                .iter()
                .map(|(k, s)| format!("\"{k}\":[{},{},{}]", s.n, s.sum, s.max))
                .collect();
            let _ = writeln!(file, "STAT {{\"at\":{at},\"queued\":{queued},{}}}", said.join(","));
        }
    }
}

/// Adds a value: a time in microseconds, or a count.
pub fn value(kind: &str, value: u64) {
    if !on() {
        return;
    }
    let mut stats = STATS.lock().unwrap();
    if !stats.contains_key(kind) {
        stats.insert(kind.to_owned(), Stat::default());
    }
    let stat = stats.get_mut(kind).unwrap();
    stat.n += 1;
    stat.sum += value;
    stat.max = stat.max.max(value);
}

pub struct Doing(Option<(u64, String, Instant)>);

/// Does a thing until the guard is dropped.
pub fn doing(kind: &str, what: &str) -> Doing {
    if !on() {
        return Doing(None);
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let now = Instant::now();
    DOING.lock().unwrap().insert(id, (kind.to_owned(), what.to_owned(), now));
    let name = if what.is_empty() { kind.to_owned() } else { format!("{kind}:{what}") };
    Doing(Some((id, name, now)))
}

impl Drop for Doing {
    fn drop(&mut self) {
        if let Some((id, name, since)) = self.0.take() {
            let took = since.elapsed();
            DOING.lock().unwrap().remove(&id);
            value(&name, took.as_micros() as u64);
            if took > Duration::from_secs(2) && name != "w.idle" {
                value(&format!("long {name}"), took.as_micros() as u64);
            }
        }
    }
}

/// The last parts of a path of a source or a type.
pub fn short(of: &str) -> String {
    let of = of.split('<').next().unwrap_or("").replace('\\', "/").replace("::{{closure}}", "");
    let of = of.rsplit('/').next().unwrap_or("").to_owned();
    let parts: Vec<&str> = of.rsplit("::").take(2).collect();
    parts.into_iter().rev().collect::<Vec<_>>().join("::")
}

/// Pages that the connection read from the file, wrote and spilled since the last call, and its hits.
#[allow(unsafe_code)]
pub fn pages(kind: &str, connection: &rusqlite::Connection) {
    if !on() {
        return;
    }
    for (name, op) in [("hit", 7), ("miss", 8), ("write", 9), ("spill", 12)] {
        let (mut now, mut high) = (0, 0);
        // SAFETY: a probe; the handle is that of an open connection.
        let said = unsafe {
            rusqlite::ffi::sqlite3_db_status(connection.handle(), op, &mut now, &mut high, 1)
        };
        if said == 0 {
            value(&format!("{kind}.{name}"), now.max(0) as u64);
        }
    }
}
