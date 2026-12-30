//! The resident memory, the open handles and the processor's time of a process, as the system counts
//! them, for the soak.
//!
//! The kit reads them through what each system gives without code that is unsafe:
//!
//! - **Linux**: `VmRSS` of `/proc/<pid>/status`, and the entries of `/proc/<pid>/fd`.
//! - **macOS**: `ps -o rss= -p <pid>`, and the lines of `lsof -n -P -p <pid>` but the first.
//! - **Windows**: `WorkingSet64` and `HandleCount` of `Get-Process -Id <pid>`, through
//!   `powershell.exe -NoProfile -NonInteractive`.
//!
//! The time of the processor ([`processor`]) comes from the same three places: `utime` and `stime` of
//! `/proc/<pid>/stat`, `ps -o time= -p <pid>`, and `TotalProcessorTime` of `Get-Process`.
//!
//! The three count different things under the same name: a handle of Windows is not a descriptor
//! of a file, and `lsof` lists the mapped libraries beside the open files. A soak therefore compares
//! a process with itself on the same system, a day of its week with an earlier day, and never one
//! system with another.

use std::fmt;
#[cfg(not(target_os = "linux"))]
use std::io::Read as _;
#[cfg(not(target_os = "linux"))]
use std::process::{Command, Stdio};
use std::time::Duration;

/// What a process holds at one moment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Usage {
    /// Its resident memory, in bytes.
    pub resident: u64,
    /// Its open handles: descriptors of files and sockets on Linux and macOS, the handles of the
    /// process on Windows.
    pub handles: u64,
}

/// Why the usage of a process could not be read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Unmeasured(pub String);

impl fmt::Display for Unmeasured {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the usage of the process could not be read: {}", self.0)
    }
}

impl std::error::Error for Unmeasured {}

/// How a usage grew over the days of a week, where it grew past what a level process allows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Grew {
    /// What grew: `resident` or `handles`.
    pub what: &'static str,
    /// The day from which it is judged, counted from 1.
    pub day: usize,
    /// Its value on that day.
    pub first: u64,
    /// Its value on the last day.
    pub last: u64,
}

impl fmt::Display for Grew {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the {} grew from {} on day {} to {} on the last",
            self.what, self.first, self.day, self.last
        )
    }
}

/// The rule of a leak: a process whose work is the same each day holds as much on its last day as
/// on the day `from`, within a fifth, and its handles within `slack` beside the fifth. `days` holds
/// one usage for the end of each day, and `from` counts from 0: it is the first day at whose end
/// the memory of the process is filled, which is the second at the soonest, since the caches of the
/// daemon fill on the first. A week with no day after it has none to judge, and is level.
pub fn level(days: &[Usage], from: usize, slack: u64) -> Result<(), Grew> {
    let (Some(first), Some(last)) = (
        days.get(from),
        days.get(from + 1..).and_then(<[Usage]>::last),
    ) else {
        return Ok(());
    };
    let within = |first: u64, slack: u64| first.saturating_add(first / 5).saturating_add(slack);
    let grew = |what, first, last| {
        Err(Grew {
            what,
            day: from + 1,
            first,
            last,
        })
    };
    if last.resident > within(first.resident, 0) {
        return grew("resident", first.resident, last.resident);
    }
    if last.handles > within(first.handles, slack) {
        return grew("handles", first.handles, last.handles);
    }
    Ok(())
}

/// How long a program of the system may take to say what a process holds: `powershell.exe` starts
/// in a second, and in many on a loaded machine.
#[cfg(not(target_os = "linux"))]
const ASK_WAIT: Duration = Duration::from_secs(60);

/// What the process `pid` holds now.
pub fn of(pid: u32) -> Result<Usage, Unmeasured> {
    of_system(pid)
}

#[cfg(target_os = "linux")]
fn of_system(pid: u32) -> Result<Usage, Unmeasured> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status"))
        .map_err(|why| Unmeasured(format!("/proc/{pid}/status: {why}")))?;
    let resident = resident_of_status(&status)
        .ok_or_else(|| Unmeasured(format!("/proc/{pid}/status holds no VmRSS")))?;
    let handles = std::fs::read_dir(format!("/proc/{pid}/fd"))
        .map_err(|why| Unmeasured(format!("/proc/{pid}/fd: {why}")))?
        .count();
    Ok(Usage {
        resident,
        handles: u64::try_from(handles).unwrap_or(u64::MAX),
    })
}

#[cfg(target_os = "macos")]
fn of_system(pid: u32) -> Result<Usage, Unmeasured> {
    let rss = output_within(
        Command::new("ps").args(["-o", "rss=", "-p", &pid.to_string()]),
        ASK_WAIT,
    )?;
    let kib: u64 = rss
        .trim()
        .parse()
        .map_err(|_| Unmeasured(format!("ps gave no resident memory: {rss:?}")))?;
    let open = output_within(
        Command::new("lsof").args(["-n", "-P", "-p", &pid.to_string()]),
        ASK_WAIT,
    )?;
    let handles = open.lines().skip(1).count();
    Ok(Usage {
        resident: kib.saturating_mul(1024),
        handles: u64::try_from(handles).unwrap_or(u64::MAX),
    })
}

#[cfg(windows)]
fn of_system(pid: u32) -> Result<Usage, Unmeasured> {
    let script =
        format!("$p = Get-Process -Id {pid} -ErrorAction Stop; $p.WorkingSet64; $p.HandleCount");
    let text = output_within(
        Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &script]),
        ASK_WAIT,
    )?;
    of_windows_lines(&text).ok_or_else(|| Unmeasured(format!("Get-Process gave: {text:?}")))
}

/// The time that the process `pid` took of the processors since it started, in the program and in the
/// system for it, all its threads together. A program of the system reads it on Windows and macOS, so
/// what the process takes while that program starts is in it.
pub fn processor(pid: u32) -> Result<Duration, Unmeasured> {
    processor_of_system(pid)
}

#[cfg(target_os = "linux")]
fn processor_of_system(pid: u32) -> Result<Duration, Unmeasured> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .map_err(|why| Unmeasured(format!("/proc/{pid}/stat: {why}")))?;
    processor_of_stat(&stat)
        .ok_or_else(|| Unmeasured(format!("/proc/{pid}/stat holds no time of the processor")))
}

#[cfg(target_os = "macos")]
fn processor_of_system(pid: u32) -> Result<Duration, Unmeasured> {
    // The decimal point of `ps` is that of the language of the environment.
    let time = output_within(
        Command::new("ps")
            .args(["-o", "time=", "-p", &pid.to_string()])
            .env("LC_ALL", "C"),
        ASK_WAIT,
    )?;
    processor_of_ps(&time)
        .ok_or_else(|| Unmeasured(format!("ps gave no time of the processor: {time:?}")))
}

#[cfg(windows)]
fn processor_of_system(pid: u32) -> Result<Duration, Unmeasured> {
    let script = format!("(Get-Process -Id {pid} -ErrorAction Stop).TotalProcessorTime.Ticks");
    let text = output_within(
        Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &script]),
        ASK_WAIT,
    )?;
    processor_of_ticks(&text).ok_or_else(|| Unmeasured(format!("Get-Process gave: {text:?}")))
}

/// Runs a program of the system and gives what it wrote on its standard output, where it ended
/// with success within `wait`. One that has not ended by then is killed.
#[cfg(not(target_os = "linux"))]
fn output_within(command: &mut Command, wait: Duration) -> Result<String, Unmeasured> {
    use crate::runner::process::{REAP_WAIT, TICK, until};
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|why| Unmeasured(format!("{program} does not start: {why}")))?;
    // The output is read beside the wait, so that a long one cannot fill the pipe and hold the
    // program.
    let mut out = child.stdout.take().expect("the output is piped");
    let reading = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = out.read_to_string(&mut text);
        text
    });
    let status = until(wait, TICK, || child.try_wait().transpose());
    let Some(status) = status else {
        let _ = child.kill();
        let _ = until(REAP_WAIT, TICK, || child.try_wait().transpose());
        return Err(Unmeasured(format!("{program} did not end within {wait:?}")));
    };
    let text = reading.join().unwrap_or_default();
    match status {
        Ok(status) if status.success() => Ok(text),
        Ok(status) => Err(Unmeasured(format!("{program} ended with {status}"))),
        Err(why) => Err(Unmeasured(format!("{program}: {why}"))),
    }
}

/// The resident memory of `VmRSS` in a status file of Linux, in bytes.
pub fn resident_of_status(status: &str) -> Option<u64> {
    let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    let mut words = line["VmRSS:".len()..].split_whitespace();
    let kib: u64 = words.next()?.parse().ok()?;
    match words.next() {
        Some("kB") => kib.checked_mul(1024),
        _ => None,
    }
}

/// The time of the processor in a line of `/proc/<pid>/stat`: its fields 14 and 15, in hundredths of
/// a second, which is what Linux counts them in for a program on every processor that Hive is built
/// for. The second field is the name of the program in brackets, which may hold spaces and brackets.
pub fn processor_of_stat(stat: &str) -> Option<Duration> {
    let (_, fields) = stat.rsplit_once(')')?;
    let mut times = fields.split_whitespace().skip(11);
    let user: u64 = times.next()?.parse().ok()?;
    let system: u64 = times.next()?.parse().ok()?;
    Some(Duration::from_millis(
        user.checked_add(system)?.checked_mul(10)?,
    ))
}

/// The time of the processor that `ps -o time=` printed: minutes and seconds with their hundredths,
/// as `12:34.56`, with the hours before them where there are any.
pub fn processor_of_ps(text: &str) -> Option<Duration> {
    let seconds = (text.trim().split(':')).try_fold(0.0, |sum, part| {
        Some(sum * 60.0 + part.parse::<f64>().ok()?)
    })?;
    Duration::try_from_secs_f64(seconds).ok()
}

/// The time of the processor that `Get-Process` printed as one count of 100 ns.
pub fn processor_of_ticks(text: &str) -> Option<Duration> {
    let ticks: u64 = text.trim().parse().ok()?;
    Some(Duration::from_nanos(ticks.checked_mul(100)?))
}

/// The usage that `Get-Process` printed as two numbers on two lines: the working set in bytes,
/// then the count of handles.
pub fn of_windows_lines(text: &str) -> Option<Usage> {
    let mut numbers = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let resident = numbers.next()?.parse().ok()?;
    let handles = numbers.next()?.parse().ok()?;
    match numbers.next() {
        None => Some(Usage { resident, handles }),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    use super::{
        Grew, Usage, level, of, of_windows_lines, processor, processor_of_ps, processor_of_stat,
        processor_of_ticks, resident_of_status,
    };

    /// The usage of a day of a week.
    fn day(resident_mib: u64, handles: u64) -> Usage {
        Usage {
            resident: resident_mib << 20,
            handles,
        }
    }

    #[test]
    fn the_usage_of_the_test_itself_is_read_and_more_than_nothing() {
        let usage = of(std::process::id()).expect("the usage of this process is read");
        assert!(
            usage.resident > 1 << 20,
            "a running test holds more than a mebibyte: {usage:?}"
        );
        assert!(
            usage.handles > 0,
            "a running test holds a handle: {usage:?}"
        );
    }

    #[test]
    fn a_handle_held_open_is_counted() {
        // The other tests of this process open and close handles beside it, so the count is read
        // again on a later try where they closed as many as this one opened.
        const HELD: u64 = 64;
        let mut seen = Vec::new();
        for _ in 0..3 {
            let before = of(std::process::id()).expect("a usage").handles;
            let held: Vec<File> = (0..HELD)
                .map(|_| {
                    File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
                        .expect("a file opens")
                })
                .collect();
            let during = of(std::process::id()).expect("a usage").handles;
            drop(held);
            if during >= before + HELD / 2 {
                return;
            }
            seen.push((before, during));
        }
        panic!("{HELD} files held open add to the handles: before and during, {seen:?}");
    }

    #[test]
    fn vm_rss_reads_in_bytes() {
        let status = "Name:\thive\nVmPeak:\t  9000 kB\nVmRSS:\t   5120 kB\nThreads:\t4\n";
        assert_eq!(resident_of_status(status), Some(5120 * 1024));
        assert_eq!(resident_of_status("Name:\thive\n"), None);
        assert_eq!(resident_of_status("VmRSS:\t5120 MB\n"), None);
    }

    #[test]
    fn the_lines_of_get_process_read() {
        assert_eq!(
            of_windows_lines("52428800\r\n311\r\n"),
            Some(Usage {
                resident: 52_428_800,
                handles: 311
            })
        );
        assert_eq!(of_windows_lines("52428800\r\n"), None);
        assert_eq!(of_windows_lines("52428800\r\n311\r\n7\r\n"), None);
        assert_eq!(of_windows_lines("Get-Process : no process\r\n"), None);
    }

    #[test]
    fn the_time_of_the_processor_reads_on_each_system() {
        let stat = "7 (a (b) c) S 1 7 7 0 -1 4194560 900 0 0 0 1234 66 0 0 20 0 9 0 500 1000 200";
        assert_eq!(processor_of_stat(stat), Some(Duration::from_secs(13)));
        assert_eq!(processor_of_stat("7 (hive) S 1 7"), None);
        for (text, millis) in [
            ("  0:00.02\n", 20),
            ("12:34.50\n", 754_500),
            ("1:00:01.00", 3_601_000),
        ] {
            assert_eq!(
                processor_of_ps(text),
                Some(Duration::from_millis(millis)),
                "{text}"
            );
        }
        assert_eq!(processor_of_ps(""), None);
        assert_eq!(processor_of_ps("-1:00"), None);
        assert_eq!(
            processor_of_ticks("1350000000\r\n"),
            Some(Duration::from_secs(135))
        );
        assert_eq!(processor_of_ticks("Get-Process : no process\r\n"), None);
    }

    #[test]
    fn the_time_of_the_processor_of_the_test_itself_grows_with_its_work() {
        let before = processor(std::process::id()).expect("the time of this process is read");
        // Work until the system says that it took some: the count bounds the test and not a clock.
        let grew = (0..200_u64).any(|round| {
            let work = (0..5_000_000_u64).fold(round, |sum, n| std::hint::black_box(sum ^ n));
            std::hint::black_box(work);
            round % 20 == 19
                && processor(std::process::id()).expect("the time of this process is read") > before
        });
        assert!(
            grew,
            "the work of the test takes time of the processor: {before:?} before it"
        );
    }

    #[test]
    fn a_process_that_is_gone_is_unmeasured() {
        let mut gone = if cfg!(windows) {
            let mut command = Command::new("cmd.exe");
            command.args(["/C", "exit 0"]);
            command
        } else {
            Command::new("true")
        };
        let mut child = gone
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("a program of the system starts");
        let pid = child.id();
        child.wait().expect("the program ends");
        let read = of(pid);
        assert!(
            read.is_err(),
            "a process that ended and was reaped is unmeasured: {read:?}"
        );
        let read = processor(pid);
        assert!(read.is_err(), "and so is its time: {read:?}");
    }

    #[test]
    fn a_memory_that_grows_each_day_is_a_leak() {
        let week: Vec<Usage> = (0..7).map(|n| day(100 + 10 * n, 40)).collect();
        assert_eq!(
            level(&week, 1, 48),
            Err(Grew {
                what: "resident",
                day: 2,
                first: 110 << 20,
                last: 160 << 20
            })
        );
    }

    #[test]
    fn a_memory_that_fills_on_the_first_day_and_stays_is_level() {
        let mut week = vec![day(20, 30)];
        week.extend((0..6).map(|n| day(100 + n % 2 * 15, 40 + n)));
        assert_eq!(level(&week, 1, 48), Ok(()));
        // A fifth above the second day is level, and a byte more is not.
        let edge = [day(20, 30), day(100, 40), day(100, 40)];
        let mut fifth = edge;
        fifth[2].resident += (100 << 20) / 5;
        assert_eq!(level(&fifth, 1, 0), Ok(()));
        fifth[2].resident += 1;
        assert!(level(&fifth, 1, 0).is_err());
    }

    #[test]
    fn a_memory_that_fills_until_a_later_day_is_judged_from_that_day() {
        // A daemon that folds nothing before its first tick, on a machine that posts three days of
        // the week by then: level from the fourth day, and grown from the second.
        let week: Vec<Usage> = [70, 130, 190, 210, 215, 215, 215]
            .map(|m| day(m, 40))
            .to_vec();
        assert_eq!(level(&week, 3, 48), Ok(()));
        assert_eq!(
            level(&week, 1, 48),
            Err(Grew {
                what: "resident",
                day: 2,
                first: 130 << 20,
                last: 215 << 20
            })
        );
        // A leak after that day is a leak, and the last day alone has no day to judge.
        let mut leaks = week.clone();
        leaks[6] = day(253, 40);
        assert!(level(&leaks, 3, 48).is_err());
        assert_eq!(level(&leaks, 6, 48), Ok(()));
    }

    #[test]
    fn a_handle_kept_for_each_session_is_a_leak() {
        // A thousand sessions a day, of which one in ten keeps a handle.
        let week: Vec<Usage> = (0..7).map(|n| day(100, 40 + 100 * n)).collect();
        assert_eq!(
            level(&week, 1, 48),
            Err(Grew {
                what: "handles",
                day: 2,
                first: 140,
                last: 640
            })
        );
        // The slack and a fifth beside the second day are level, and one handle more is not.
        let mut edge = [day(100, 40), day(100, 140), day(100, 140 + 28 + 48)];
        assert_eq!(level(&edge, 1, 48), Ok(()));
        edge[2].handles += 1;
        assert!(level(&edge, 1, 48).is_err());
    }
}
