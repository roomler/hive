//! What a flush of a file does to the reads and the writes of the same file, on Windows. A probe, never merged.
//! flushprobe <folder> <file MiB> <dirty pages> <rounds> [kinds] [flushes] [pages that the file grows by before each flush]
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::windows::fs::{FileExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
type H = *mut core::ffi::c_void;
#[link(name = "kernel32")]
extern "system" {
    fn CreateFileMappingW(f: H, a: H, p: u32, hi: u32, lo: u32, n: *const u16) -> H;
    fn MapViewOfFile(m: H, a: u32, hi: u32, lo: u32, n: usize) -> *mut u8;
    fn UnmapViewOfFile(p: *const u8) -> i32;
    fn CloseHandle(h: H) -> i32;
}
#[link(name = "ntdll")]
extern "system" {
    fn NtFlushBuffersFileEx(f: H, flags: u32, p: H, n: u32, io: *mut [usize; 2]) -> i32;
}
const PAGE: usize = 4096;
struct Rng(u64);
impl Rng { fn next(&mut self, n: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 % n } }
fn open(p: &str, flags: u32) -> File { OpenOptions::new().read(true).write(true).custom_flags(flags).open(p).unwrap() }
fn make(p: &str, mib: u64) { let mut f = File::create(p).unwrap(); let b = vec![7u8; 1 << 20]; for _ in 0..mib { f.write_all(&b).unwrap(); } f.sync_all().unwrap(); }
struct Map { p: *mut u8, m: H }
unsafe impl Send for Map {}
impl Map { fn of(f: &File) -> Self { unsafe { let m = CreateFileMappingW(f.as_raw_handle() as H, std::ptr::null_mut(), 2, 0, 0, std::ptr::null()); assert!(!m.is_null()); let p = MapViewOfFile(m, 4, 0, 0, 0); assert!(!p.is_null()); Self { p, m } } } }
impl Drop for Map { fn drop(&mut self) { unsafe { UnmapViewOfFile(self.p); CloseHandle(self.m); } } }
fn flush(f: &File, how: u32) { if how == 0 { f.sync_data().unwrap(); return; } let mut io = [0usize; 2]; let s = unsafe { NtFlushBuffersFileEx(f.as_raw_handle() as H, how, std::ptr::null_mut(), 0, &mut io) }; assert!(s == 0, "NtFlushBuffersFileEx {how}: {s:#x}"); }
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (dir, mib, dirty, rounds) = (&a[1], a[2].parse::<u64>().unwrap(), a[3].parse::<u64>().unwrap(), a[4].parse::<u32>().unwrap());
    let kinds: Vec<&str> = if a.len() > 5 { a[5].split(',').collect() } else { vec!["none", "read-warm", "read-cold", "map-warm", "map-cold", "write-warm", "size", "other-warm", "other-cold"] };
    let flushes: Vec<u32> = if a.len() > 6 { a[6].split(',').map(|x| x.parse().unwrap()).collect() } else { vec![0, 4, 1] };
    // The pause between two calls beside the flush: calls without one filled the cache faster than the disk of a hosted machine empties it.
    let pause = Duration::from_micros(a.get(8).map_or(200, |x| x.parse().unwrap()));
    // A run that hangs ends by itself, with what it printed.
    std::thread::spawn(|| { std::thread::sleep(Duration::from_secs(40 * 60)); println!("ended after 40 minutes"); std::process::exit(3); });
    let grow: u64 = a.get(7).map_or(0, |x| x.parse().unwrap());
    let (db, other) = (format!("{dir}/probe-hold.db"), format!("{dir}/probe-hold.other"));
    make(&db, mib); make(&other, mib);
    let pages = mib * 256; let mut rng = Rng(88172645463325252);
    println!("file {mib} MiB, {dirty} dirty pages of 4 KiB and {grow} new ones a flush, {rounds} rounds; times in ms");
    println!("{:<6}{:<12}{:>10}{:>10}{:>8}{:>10}{:>10}{:>10}{:>12}", "flush", "beside", "flush med", "flush max", "ops", "op med", "op p99", "op max", "max/flush");
    for how in &flushes { for kind in &kinds {
        let (mut fl, mut ops, mut share) = (vec![], vec![], 0f64);
        for _ in 0..rounds {
            // Empty the cache of both files: an opening without a buffer purges what no handle and no map holds.
            for p in [&db, &other] { drop(open(p, 0x2000_0000)); }
            let c = open(&db, 0); let w = open(&db, 0); let o = open(&other, 0);
            let mut b = vec![1u8; PAGE];
            let warm: Vec<u64> = (0..256).map(|_| rng.next(pages)).collect();
            for p in &warm { w.seek_read(&mut b, p * 4096).unwrap(); o.seek_read(&mut b, p * 4096).unwrap(); }
            let map = kind.starts_with("map").then(|| Map::of(&w));
            if let Some(m) = &map { for p in &warm { b[0] ^= unsafe { m.p.add((p * 4096) as usize).read_volatile() }; } }
            for _ in 0..dirty { let p = rng.next(pages); c.seek_write(&b, p * 4096).unwrap(); }
            if grow > 0 { let end = c.metadata().unwrap().len(); c.set_len(end + grow * 4096).unwrap(); for p in 0..grow { c.seek_write(&b, end + p * 4096).unwrap(); } }
            let done = Arc::new(AtomicBool::new(false)); let went = Arc::new(AtomicBool::new(false));
            let folder = dir.to_string(); let (d, g, k, seed) = (done.clone(), went.clone(), kind.to_string(), rng.next(u64::MAX) | 1);
            let t = std::thread::spawn(move || {
                let mut rng = Rng(seed); let mut b = vec![2u8; PAGE]; let mut took: Vec<f64> = vec![]; let map = map; let mut end = o.metadata().unwrap().len();
                while !g.load(Ordering::Acquire) { std::hint::spin_loop(); }
                if k == "none" { return took; }
                while !d.load(Ordering::Acquire) {
                    let at = if k.ends_with("warm") { warm[rng.next(256) as usize] } else { rng.next(pages) } * 4096;
                    let t = Instant::now();
                    match k.as_str() {
                        "read-warm" | "read-cold" => { w.seek_read(&mut b, at).unwrap(); }
                        "other-warm" | "other-cold" => { o.seek_read(&mut b, at).unwrap(); }
                        "map-make" => { let m = Map::of(&w); b[0] ^= unsafe { m.p.add(at as usize).read_volatile() }; }
                        "map-warm" | "map-cold" => { b[0] ^= unsafe { map.as_ref().unwrap().p.add(at as usize).read_volatile() }; }
                        "write-warm" => { w.seek_write(&b, at).unwrap(); }
                        // What a job may do beside the flush of the database: write the journal, grow it, and
                        // write and sync the file of a body.
                        "other-write" => { o.seek_write(&b, at).unwrap(); }
                        "other-append" => { o.seek_write(&b, end).unwrap(); end += 4096; }
                        "other-size" => { std::hint::black_box(o.metadata().unwrap().len()); }
                        "body-sync" => { let p = format!("{folder}/body-{}", took.len()); let mut f = File::create(&p).unwrap(); f.write_all(&b).unwrap(); f.sync_all().unwrap(); drop(f); let _ = std::fs::remove_file(p); }
                        "body-write" => { let p = format!("{folder}/body-{}", took.len()); let mut f = File::create(&p).unwrap(); f.write_all(&b).unwrap(); drop(f); let _ = std::fs::remove_file(p); }
                        "size" => { std::hint::black_box(w.metadata().unwrap().len()); }
                        x => panic!("{x}"),
                    }
                    took.push(t.elapsed().as_secs_f64() * 1e3);
                    std::thread::sleep(pause);
                }
                took
            });
            let t0 = Instant::now(); went.store(true, Ordering::Release);
            flush(&c, *how); let f = t0.elapsed().as_secs_f64() * 1e3; done.store(true, Ordering::Release);
            let took = t.join().unwrap(); let m = took.iter().cloned().fold(0.0, f64::max); share = share.max(m / f); fl.push(f); println!("  {kind}: flush {f:.0} ms, {} calls, longest {m:.1} ms", took.len()); ops.extend(took);
            c.sync_data().unwrap();
        }
        fl.sort_by(f64::total_cmp); ops.sort_by(f64::total_cmp); let q = |v: &Vec<f64>, p: f64| if v.is_empty() { 0.0 } else { v[((v.len() - 1) as f64 * p) as usize] };
        println!("{:<6}{:<12}{:>10.1}{:>10.1}{:>8}{:>10.3}{:>10.2}{:>10.1}{:>11.0}%", how, kind, q(&fl, 0.5), q(&fl, 1.0), ops.len(), q(&ops, 0.5), q(&ops, 0.99), q(&ops, 1.0), share * 100.0);
    } }
    let _ = std::fs::remove_file(db); let _ = std::fs::remove_file(other);
}
