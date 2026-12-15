//! Telemetry out: the runs, agents, sessions, model requests and tool calls of the log, sent as
//! OpenTelemetry traces and metrics in the conventions for generative-AI systems
//! (`docs/concepts/observability.md`).
//!
//! The export is one more reader of the log. It reads with a reader of its own and keeps its own
//! projections of the tree, of time and of cost ([`follow::Seen`]), on a thread of its own, so
//! nothing of the ingest waits for it: a collector that is slow, refuses or cannot be reached holds
//! back the export alone, which catches up when the collector answers again.
//!
//! It is off until the person switches it on, with the file `export.toml` in the home of Hive
//! ([`settings`]).
//!
//! A run is one trace. Its spans are built from the projections and sent once no event of the run
//! came for the time `settle`, or once the first event that they do not hold has waited for the
//! time `interval` while events keep coming. The ids of a trace and of its spans follow from the
//! ids of Hive, so a span that changes is sent again under the same ids, and a span that did not
//! change is not sent again ([`follow::Arrivals`]). A span that is still open is sent with the
//! time of the latest event under it as its end, and the attribute `hive.open`. The metrics are
//! sums since the export was switched on, sent at each interval ([`measures`]).
//!
//! The first send of a run that Hive opened around a session that the person started by hand
//! waits for the report of the lineage of that session, or for the time `late`: the report may join
//! the session to another and absorb the run, which then sends no trace of its own.
//!
//! The traces and the metrics are held alone: each has its own wait after a post that was not
//! taken, so a collector that refuses one signal holds back that signal alone.
//!
//! What it sent is kept between two starts of the daemon ([`state`]): at a start it sends again
//! every run that an event touched after the position that it kept, and every run that it kept as
//! pending, so the collector takes each span at least once.
//!
//! It sends names, numbers and durations, and never content ([`privacy`]). It sends traces and
//! metrics, never logs, and the daemon takes in logs alone, so nothing that it sends comes back
//! into the log.

pub mod conventions;
pub mod follow;
pub mod measures;
pub mod otlp;
pub mod privacy;
pub mod settings;
pub mod spans;
pub mod state;
pub mod steps;

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::Arc;

use hive_core::clock::Clock;
use hive_core::cost::PriceTable;
use hive_core::id::RunId;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Position, Reader, StoreError};
use hive_store::projections::cost::day::Zone;

use self::follow::{Arrivals, PAGE, Seen, Touched, later, take, touched_after};
use self::measures::{Fixed, Starts};
use self::otlp::wire::{self, Resource};
use self::otlp::{Backoff, MOST_BATCH, Outcome, Signal, outcome};
use self::spans::{SpanId, Trace, TraceId, digest, trace};
use self::state::State;

pub use self::settings::Settings;

/// What the export is given to run. Everything that it reads or writes outside its own memory
/// comes through one of these, so a test gives each of them by hand.
pub struct Given {
    /// A reader of the log that no other part of the daemon shares.
    pub reader: Box<dyn Reader>,
    /// The clock of the daemon; a test gives the simulated clock.
    pub clock: Arc<dyn Clock>,
    /// The settings, as the file said at the start of the daemon.
    pub settings: Settings,
    /// Where the export keeps its state between two starts of the daemon.
    pub kept: Box<dyn state::Kept>,
    /// The names of what the tree names by id.
    pub names: Box<dyn spans::Names>,
    /// The prices, as the projection of cost of the daemon has them.
    pub prices: PriceTable,
    /// The zone of the installation, which the projection of cost takes.
    pub zone: Zone,
    /// The way to the collector.
    pub transport: Box<dyn otlp::Transport>,
    /// The door at which what is sent is checked before it leaves the node.
    pub door: Box<dyn privacy::Door>,
    /// Where the export says what became of what it sent: the daemon's log.
    pub say: Box<dyn Say>,
}

/// The export of one daemon. It is made by [`Exporter::start`] and runs on a thread of its own
/// ([`Exporter::run`]).
pub struct Exporter {
    reader: Box<dyn Reader>,
    clock: Arc<dyn Clock>,
    settings: Settings,
    kept: Box<dyn state::Kept>,
    names: Box<dyn spans::Names>,
    transport: Box<dyn otlp::Transport>,
    door: Box<dyn privacy::Door>,
    say: Box<dyn Say>,
    /// What sends: the daemon, by its version.
    resource: Resource,
    /// The projections of the export.
    seen: Seen,
    /// When the events of each run came, and what of each was sent.
    arrivals: Arrivals,
    /// The position of the log up to which the export read; `None` builds the projections again
    /// from the whole log at the next pass.
    read: Option<Position>,
    /// The endpoint that the state is for, as text.
    endpoint: String,
    /// The time from which the export sends.
    since: Timestamp,
    /// The state as it was last kept, and when; `None` where this start kept none yet.
    kept_state: Option<(State, Timestamp)>,
    /// Whether the kept state could not be loaded: no state is kept over it until a load reads,
    /// which each pass tries.
    unread: bool,
    /// What holds back the traces after a post of them that was not taken.
    traces: Hold,
    /// What holds back the metrics after a post of them that was not taken.
    metrics: Hold,
    /// When the metrics are next sent.
    measure_at: Timestamp,
    /// Where the sum of each series of the metrics starts.
    starts: Starts,
    /// The series of each session and of each request, fixed the first time that they counted.
    fixed: Fixed,
    /// The wait before the next pass after a pass that failed.
    failing: Backoff,
    /// What the export said, so that it says each change once.
    voice: Voice,
}

impl fmt::Debug for Exporter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Exporter")
            .field("endpoint", &self.endpoint)
            .field("since", &self.since)
            .field("read", &self.read)
            .field("traces", &self.traces)
            .field("metrics", &self.metrics)
            .field("measure_at", &self.measure_at)
            .finish_non_exhaustive()
    }
}

/// What one pass of the export did.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Pass {
    /// The entries of the log that it read.
    pub read: usize,
    /// The runs whose changed spans the collector took.
    pub sent: Vec<RunId>,
    /// Whether it sent the metrics.
    pub measured: bool,
    /// When the export wants its next pass if the log does not grow before then; `None` where it
    /// waits for the log alone.
    pub next: Option<Timestamp>,
}

/// What wakes the export between two passes. The daemon gives one that wakes when the log grows,
/// when a time of its clock comes, or when the daemon stops; a test gives one that moves the
/// simulated clock.
pub trait Wake: Send {
    /// Waits until the log grows, the time `until` comes, or the daemon stops.
    fn wait(&mut self, until: Option<Timestamp>) -> Woken;
}

/// Why [`Wake::wait`] returned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Woken {
    /// The log grew.
    Grown,
    /// The time came.
    Due,
    /// The daemon stops.
    Stop,
}

/// What the export says about itself, once for each change of what is so.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Said {
    /// The export started, with the endpoint as the settings name it, its headers left out.
    On {
        /// The endpoint.
        endpoint: String,
        /// Whether the names of runs, agents, projects and nodes go in clear to a host off the
        /// node, which `off_node_in_clear = true` in `export.toml` alone allows.
        names_in_clear: bool,
        /// Whether headers go in clear to a host off the node: `http` to an address that is not a
        /// loopback address, with at least one header.
        headers_in_clear: bool,
    },
    /// The state that the export kept did not read, so it started afresh: it sends from now, as
    /// at its first switch-on.
    Afresh {
        /// Why the state did not read.
        why: String,
    },
    /// The state that the export kept could not be read, as a file that another program holds
    /// for a moment. The export keeps no state over it, sends from now meanwhile, and tries the
    /// load again at each pass: once it reads, the export sends from the time that it holds, and
    /// the runs that it holds.
    Unread {
        /// Why it could not be read.
        why: String,
    },
    /// The time of the switch-on that the state kept stands after now, as after a clock that went
    /// back: the export takes now as that time.
    Ahead {
        /// The time that the state kept.
        since: Timestamp,
    },
    /// The collector cannot be reached, or answers that it cannot take more of a signal now; the
    /// export keeps what it has of that signal and tries again.
    Behind {
        /// The signal.
        signal: Signal,
        /// What happened, with no header and no body in it.
        why: String,
    },
    /// The collector refused a signal in a way that trying again soon does not mend, such as a
    /// refused token or a wrong path. The export tries that signal again at the longest wait.
    Refused {
        /// The signal.
        signal: Signal,
        /// The status of the answer.
        status: u16,
    },
    /// The collector refused a batch for good, and the export dropped it.
    Dropped {
        /// The status of the answer.
        status: u16,
        /// The spans that were in the batch.
        spans: usize,
    },
    /// The collector took a batch and said that it refused some of its items: said once, until
    /// a batch is taken whole.
    Partly {
        /// The items that it refused.
        refused: u64,
    },
    /// The door held a batch, which was not sent.
    Held {
        /// The spans that were in the batch.
        spans: usize,
    },
    /// The collector took a signal again after it was behind or refused that signal.
    CaughtUp {
        /// The signal.
        signal: Signal,
    },
    /// A pass failed: the log could not be read, or the state could not be kept. The export tries
    /// again after a wait, and reads the log again from the whole where it could not read it.
    Failed {
        /// What failed.
        why: String,
    },
}

/// Where the export says what it did.
pub trait Say: Send {
    /// Says one thing.
    fn say(&mut self, said: &Said);
}

/// Why the export stopped, or could not start.
#[derive(Debug)]
#[non_exhaustive]
pub enum ExportError {
    /// The log could not be read.
    Read(StoreError),
    /// The state could not be kept.
    Kept(io::Error),
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(error) => write!(f, "the export could not read the log: {error}"),
            Self::Kept(error) => write!(f, "the export could not keep its state: {error}"),
        }
    }
}

impl std::error::Error for ExportError {}

impl Exporter {
    /// Reads the state that was kept, or makes a fresh one whose time `since` is now; builds the
    /// projections of the export from the whole log; and marks the runs to send: those that an
    /// event after the position of the state touched, and those that the state holds as pending.
    ///
    /// A state that is not there, or that is for another endpoint, starts afresh; one that does
    /// not read starts afresh and is said. A state that could not be read, as a file that another
    /// program holds, is said, and no state is kept over it: the export sends from now meanwhile,
    /// and each pass tries the load again before it keeps anything ([`Said::Unread`]). A kept
    /// time `since` that stands after now is taken as now, and said ([`Said::Ahead`]). The state
    /// is kept at once, so the time `since` of a first start stands from then on; where it cannot
    /// be kept, that is said, and each pass tries again. It fails only where the log cannot be read.
    pub fn start(given: Given) -> Result<Self, ExportError> {
        let Given {
            reader,
            clock,
            settings,
            mut kept,
            names,
            prices,
            zone,
            transport,
            door,
            mut say,
        } = given;
        let now = clock.now();
        let endpoint = settings.endpoint.to_string();
        say.say(&Said::On {
            endpoint: endpoint.clone(),
            names_in_clear: settings.names_in_clear(),
            headers_in_clear: settings.headers_in_clear(),
        });
        let (loaded, unread) = match load(&mut *kept, &mut *say) {
            Ok(loaded) => (loaded, false),
            Err(error) => {
                say.say(&Said::Unread {
                    why: format!("the state could not be read: {error}"),
                });
                (None, true)
            }
        };
        let loaded = loaded.filter(|state| state.endpoint == endpoint);
        let state = loaded
            .clone()
            .unwrap_or_else(|| State::fresh(endpoint.clone(), now));
        let mut seen = Seen::new(prices, zone);
        let (read, _) = take(&mut seen, &*reader, None, PAGE).map_err(ExportError::Read)?;
        seen.touched();
        let mut exporter = Self {
            reader,
            clock,
            kept,
            names,
            transport,
            door,
            say,
            resource: wire::resource(otlp::VERSION),
            seen,
            arrivals: Arrivals::default(),
            read,
            endpoint,
            since: now,
            kept_state: None,
            unread,
            traces: Hold::default(),
            metrics: Hold::default(),
            measure_at: now,
            starts: Starts::new(now),
            fixed: Fixed::new(settings.late),
            failing: Backoff::default(),
            voice: Voice::default(),
            settings,
        };
        exporter.begin(state, loaded.is_some(), now)?;
        exporter.hold_first_sends();
        if let Err(error) = exporter.keep(now) {
            exporter.voice.failed(error.to_string(), &mut *exporter.say);
        }
        Ok(exporter)
    }

    /// Sends from the time `since` of a state, and marks the runs to send: those that an event
    /// after its position touched, and those that it holds as pending. A time `since` that stands
    /// after now is taken as now, and said. `kept` says whether the state is the one that was
    /// kept, which the export then compares with what it keeps next.
    fn begin(&mut self, state: State, kept: bool, now: Timestamp) -> Result<(), ExportError> {
        let since = if state.since > now {
            self.say.say(&Said::Ahead { since: state.since });
            now
        } else {
            state.since
        };
        self.since = since;
        self.measure_at = measure_after(since, now, self.settings.interval);
        self.starts = Starts::new(since);
        let touched = touched_after(&*self.reader, state.position().as_ref(), PAGE)
            .map_err(ExportError::Read)?;
        let mut runs = self.seen.runs_of(&touched);
        runs.extend(self.seen.runs_of(&Touched {
            runs: state.pending.clone(),
            ..Touched::default()
        }));
        let runs = self.wanted(runs);
        self.arrivals.came(&runs, now);
        if kept {
            self.kept_state = Some((state, now));
        }
        Ok(())
    }

    /// Where the kept state could not be loaded: tries the load again, and where it reads, sends
    /// from its time and the runs that it holds, as a start does. The fresh state of the start
    /// stands where nothing is kept, or the state is for another endpoint or does not read.
    fn load_again(&mut self, now: Timestamp) -> Result<(), ExportError> {
        if !self.unread {
            return Ok(());
        }
        let Ok(loaded) = load(&mut *self.kept, &mut *self.say) else {
            return Ok(());
        };
        self.unread = false;
        match loaded.filter(|state| state.endpoint == self.endpoint) {
            Some(state) => self.begin(state, true, now),
            None => Ok(()),
        }
    }

    /// One pass: reads what the log holds past what the export read, builds and sends the runs
    /// that are due, sends the metrics where the interval passed, and keeps the state.
    pub fn pass(&mut self) -> Result<Pass, ExportError> {
        let now = self.clock.now();
        self.rewind(now);
        let (read, count) = match take(&mut self.seen, &*self.reader, self.read.as_ref(), PAGE) {
            Ok(taken) => taken,
            Err(error) => {
                // What was taken before the error is in the projections and not in the
                // position, so the next pass builds them again from the whole log.
                self.read = None;
                return Err(ExportError::Read(error));
            }
        };
        self.read = read;
        let touched = self.seen.touched();
        let runs = self.wanted(self.seen.runs_of(&touched));
        self.arrivals.came(&runs, now);
        self.load_again(now)?;
        self.hold_first_sends();
        let mut pass = Pass {
            read: count,
            ..Pass::default()
        };
        if self.traces.free(now) {
            self.send_due(now, &mut pass.sent);
        }
        if now >= self.measure_at && self.metrics.free(now) {
            pass.measured = self.send_metrics(now);
        }
        // A run that the tree does not hold sent nothing, and is forgotten as an ended one is.
        let tree = &self.seen.tree;
        self.arrivals.forget(now, |run| {
            tree.run(run).is_none_or(|record| record.end.is_some())
        });
        self.keep(now)?;
        pass.next = Some(self.next());
        Ok(pass)
    }

    /// Runs passes until `wake` says that the daemon stops. A pass that fails is said, and the
    /// next one comes after a wait that doubles while passes fail, up to five minutes.
    pub fn run(mut self, wake: &mut dyn Wake) {
        loop {
            let until = match self.pass() {
                Ok(pass) => {
                    self.failing.taken();
                    self.voice.passed();
                    pass.next
                }
                Err(error) => {
                    self.voice.failed(error.to_string(), &mut *self.say);
                    let wait = self.failing.failed(None);
                    Some(later(self.clock.now(), wait))
                }
            };
            if wake.wait(until) == Woken::Stop {
                return;
            }
        }
    }

    /// Holds the first send of each run that Hive opened around a session that the person started
    /// by hand until the report of the lineage of that session comes, or until the bound `late`
    /// passed since the export first watched the run. Where the report joins the session to
    /// another, the run is absorbed within the bound and sends no trace of its own; past it, the
    /// trace that it sent stays.
    fn hold_first_sends(&mut self) {
        let late = self.settings.late;
        let seen = &self.seen;
        self.arrivals.hold(|run, watched| {
            (watched.sent.is_empty() && seen.awaits_lineage(run))
                .then(|| later(watched.first, late))
        });
    }

    /// Lowers each due time that stands more than its own interval after now to now and that
    /// interval, as after a clock that went back, so such a clock delays a send by one interval at
    /// most: the times at which the events of the runs came, the wait after a post that was not
    /// taken, the time of the metrics, and the times at which steps began to wait for the start of
    /// their session.
    fn rewind(&mut self, now: Timestamp) {
        self.arrivals.rewind(now);
        self.traces.rewind(now);
        self.metrics.rewind(now);
        let interval = self.settings.interval;
        self.measure_at = self.measure_at.min(later(now, interval));
        self.fixed.clamp(now);
        if let Some((_, at)) = &mut self.kept_state {
            *at = (*at).min(now);
        }
    }

    /// The runs of `runs` that the export sends: those that sampling keeps, less those whose end
    /// stands before the time `since`.
    fn wanted(&self, runs: BTreeSet<RunId>) -> BTreeSet<RunId> {
        runs.into_iter()
            .filter(|run| self.settings.sampling.keeps(*run))
            .filter(|run| {
                !self
                    .seen
                    .tree
                    .run(*run)
                    .and_then(|record| record.end.as_ref())
                    .is_some_and(|end| end.at < self.since)
            })
            .collect()
    }

    /// Builds the runs that are due and sends the spans that changed, in batches. Each span of a
    /// batch that the collector took, or dropped, or that the door held, is recorded with its
    /// digest, so it goes out again only when it changes; a run whose changed spans were all
    /// recorded waits for its next event. Where a batch was not taken, the export waits before it
    /// sends more traces: the spans of that batch and of every later one are sent again once the
    /// wait is over.
    fn send_due(&mut self, now: Timestamp, taken: &mut Vec<RunId>) {
        let due = self
            .arrivals
            .due(now, self.settings.settle, self.settings.interval);
        let mut changed: Vec<Trace> = Vec::new();
        let mut owed = Owed::default();
        for run in due {
            let built = trace(run, &self.seen, &*self.names);
            let Some(watched) = self.arrivals.watched(run) else {
                continue;
            };
            let Some(built) = built else {
                // No trace of its own: the tree does not hold its start yet, or it was absorbed,
                // and the run that absorbed it sends its spans.
                watched.built(now, []);
                continue;
            };
            let mut spans = Vec::new();
            for span in built.spans {
                let digest = digest(&span);
                if watched.sent.get(&span.id) != Some(&digest) {
                    owed.spans.insert((built.id, span.id), (run, digest));
                    spans.push(span);
                }
            }
            if spans.is_empty() {
                watched.built(now, []);
                continue;
            }
            owed.runs.insert(run);
            changed.push(Trace {
                run: built.run,
                id: built.id,
                spans,
            });
        }
        self.send(&changed, MOST_BATCH, &mut owed, now);
        for run in owed.runs {
            if owed.spans.values().any(|(of, _)| *of == run) {
                continue;
            }
            if let Some(watched) = self.arrivals.watched(run) {
                watched.built(now, []);
            }
            if !owed.lost.contains(&run) {
                taken.push(run);
            }
        }
    }

    /// Sends the spans of some traces in batches of at most `most` bytes, and records each span
    /// whose batch the collector took or dropped, or the door held. A batch that is too large is
    /// sent again in batches of half its size, and a single span that is too large is dropped.
    /// Says `false` where a batch was not taken.
    fn send(&mut self, traces: &[Trace], most: usize, owed: &mut Owed, now: Timestamp) -> bool {
        for batch in wire::batches(traces, &self.resource, most) {
            let size = batch.body.len();
            match self.post(Signal::Traces, batch.body, batch.spans.len(), now) {
                Posted::Taken => owed.paid(&batch.spans, &mut self.arrivals, false),
                Posted::Lost => owed.paid(&batch.spans, &mut self.arrivals, true),
                Posted::Stop => return false,
                Posted::TooLarge if batch.spans.len() < 2 => {
                    self.say.say(&Said::Dropped {
                        status: 413,
                        spans: batch.spans.len(),
                    });
                    owed.paid(&batch.spans, &mut self.arrivals, true);
                }
                Posted::TooLarge => {
                    let part = only(traces, &batch.spans);
                    if !self.send(&part, size / 2, owed, now) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Sends the metrics since `since`, where any series holds a point. Says whether the
    /// collector took them.
    fn send_metrics(&mut self, now: Timestamp) -> bool {
        let metrics = measures::measure(&self.seen, self.since, now, &mut self.fixed);
        let next = measure_after(self.since, now, self.settings.interval);
        if metrics.iter().all(|metric| metric.series.is_empty()) {
            self.measure_at = next;
            return false;
        }
        let sent = self.starts.take(&metrics, now);
        let starts = &self.starts;
        let body = wire::metrics(&sent, &self.resource, now, &|metric, series| {
            starts.start(metric, series)
        });
        let posted = self.post(Signal::Metrics, body, 0, now);
        if posted != Posted::Stop {
            self.measure_at = next;
        }
        if posted == Posted::TooLarge {
            self.say.say(&Said::Dropped {
                status: 413,
                spans: 0,
            });
        }
        posted == Posted::Taken
    }

    /// Passes one batch through the door and posts it, and takes in what the answer means for its
    /// signal: the backoff, the wait before the next post, and what is said. `spans` is the count
    /// of the spans in the batch, for what is said of it. A post that the stop of the daemon ended
    /// is no trouble of the collector: it sets no wait, and nothing is said of it.
    fn post(&mut self, signal: Signal, body: Vec<u8>, spans: usize, now: Timestamp) -> Posted {
        let Some(body) = privacy::pass(&*self.door, body, spans, &mut *self.say) else {
            return Posted::Lost;
        };
        let answer = self.transport.post(signal, &body);
        if answer
            .as_ref()
            .is_err_and(|error| error.kind() == io::ErrorKind::Interrupted)
        {
            return Posted::Stop;
        }
        let why = match &answer {
            Ok(answer) => format!("the collector answered {}", answer.status),
            Err(error) => format!("the collector could not be reached: {}", error.kind()),
        };
        let hold = match signal {
            Signal::Traces => &mut self.traces,
            Signal::Metrics => &mut self.metrics,
        };
        let say = &mut *self.say;
        match outcome(answer) {
            Outcome::Taken { refused } => {
                hold.taken();
                self.voice.reached(signal, say);
                self.voice.taken(refused, say);
                Posted::Taken
            }
            Outcome::Again { after } => {
                let wait = hold.backoff.failed(after);
                hold.retry = Some((later(now, wait), wait));
                self.voice
                    .trouble(signal, Trouble::Behind, say, || Said::Behind {
                        signal,
                        why,
                    });
                Posted::Stop
            }
            Outcome::TooLarge => Posted::TooLarge,
            Outcome::Refused { status } => {
                let wait = Backoff::longest();
                hold.retry = Some((later(now, wait), wait));
                self.voice
                    .trouble(signal, Trouble::Refused(status), say, || Said::Refused {
                        signal,
                        status,
                    });
                Posted::Stop
            }
            Outcome::Dropped { status } => {
                hold.taken();
                self.voice.reached(signal, say);
                say.say(&Said::Dropped { status, spans });
                Posted::Lost
            }
        }
    }

    /// Keeps the state where it changed: at once where the pending runs, the time `since` or the
    /// endpoint changed, and where only the position moved, once the time `settle` passed since
    /// the state was last kept, since a state kept earlier sends more again at a start and loses
    /// nothing. Nothing is kept while the kept state could not be loaded, so no fresh state takes
    /// its place.
    fn keep(&mut self, now: Timestamp) -> Result<(), ExportError> {
        if self.unread {
            return Ok(());
        }
        let state = State {
            version: state::VERSION,
            endpoint: self.endpoint.clone(),
            since: self.since,
            read: self.read.map(|position| position.to_string()),
            pending: self.arrivals.waiting(),
        };
        let due = match &self.kept_state {
            None => true,
            Some((kept, at)) => {
                kept.pending != state.pending
                    || kept.since != state.since
                    || kept.endpoint != state.endpoint
                    || (kept.read != state.read && later(*at, self.settings.settle) <= now)
            }
        };
        if due {
            self.kept
                .save(&state.to_bytes())
                .map_err(ExportError::Kept)?;
            self.kept_state = Some((state, now));
        }
        Ok(())
    }

    /// The time of the next pass: the earliest of a run coming due, not before the wait of the
    /// traces, and of the time of the metrics, not before the wait of the metrics.
    fn next(&self) -> Timestamp {
        let metrics = self.metrics.after(self.measure_at);
        let runs = self
            .arrivals
            .next(self.settings.settle, self.settings.interval);
        runs.map_or(metrics, |runs| self.traces.after(runs).min(metrics))
    }
}

/// Loads the kept state: `None` where nothing is kept, or what is kept does not read, which is
/// said, and the export starts afresh; an error where it could not be read.
fn load(kept: &mut dyn state::Kept, say: &mut dyn Say) -> io::Result<Option<State>> {
    let Some(bytes) = kept.load()? else {
        return Ok(None);
    };
    match State::read(&bytes) {
        Ok(state) => Ok(Some(state)),
        Err(error) => {
            say.say(&Said::Afresh {
                why: error.to_string(),
            });
            Ok(None)
        }
    }
}

/// What holds back one signal after a post of it that was not taken. Each signal is held alone, so
/// a collector that refuses one does not hold back the other.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Hold {
    /// The wait before a post is sent again.
    backoff: Backoff,
    /// No post of the signal goes out before this time, after one that was not taken, with the
    /// wait that set it.
    retry: Option<(Timestamp, Duration)>,
}

impl Hold {
    /// Whether a post may go out at `now`.
    fn free(&self, now: Timestamp) -> bool {
        self.retry.is_none_or(|(retry, _)| retry <= now)
    }

    /// A time, or the end of the wait where that is later.
    fn after(&self, at: Timestamp) -> Timestamp {
        self.retry.map_or(at, |(retry, _)| at.max(retry))
    }

    /// The collector took a post, or dropped it for good.
    fn taken(&mut self) {
        self.backoff.taken();
        self.retry = None;
    }

    /// Lowers the end of the wait to `now` and the wait, where it stands later.
    fn rewind(&mut self, now: Timestamp) {
        if let Some((retry, wait)) = &mut self.retry {
            *retry = (*retry).min(later(now, *wait));
        }
    }
}

/// The spans that a pass owes the collector: each changed span of the runs that are due, by the
/// ids of its trace and its own, with its run and its digest, until its batch is taken, dropped
/// or held.
#[derive(Default)]
struct Owed {
    /// The spans not yet recorded.
    spans: BTreeMap<(TraceId, SpanId), (RunId, u64)>,
    /// The runs that changed spans.
    runs: BTreeSet<RunId>,
    /// The runs of which a span was dropped or held.
    lost: BTreeSet<RunId>,
}

impl Owed {
    /// Records the spans of a batch that the collector took or dropped, or the door held, with
    /// their digests, so they do not go out again until they change.
    fn paid(&mut self, spans: &[(TraceId, SpanId)], arrivals: &mut Arrivals, lost: bool) {
        for key in spans {
            let Some((run, digest)) = self.spans.remove(key) else {
                continue;
            };
            if lost {
                self.lost.insert(run);
            }
            if let Some(watched) = arrivals.watched(run) {
                watched.sent.insert(key.1, digest);
            }
        }
    }
}

/// What became of one batch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Posted {
    /// The collector took it.
    Taken,
    /// The collector dropped it, or the door held it.
    Lost,
    /// It is too large for the collector.
    TooLarge,
    /// It was not taken, and the export waits before it sends more.
    Stop,
}

/// Why the export cannot send now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Trouble {
    /// The collector cannot be reached, or asks for a wait.
    Behind,
    /// The collector refused, with this status.
    Refused(u16),
}

/// What the export said, so that it says each change of what is so once.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Voice {
    /// Why the export cannot send the traces now, as it said it.
    traces: Option<Trouble>,
    /// Why the export cannot send the metrics now, as it said it.
    metrics: Option<Trouble>,
    /// Whether it said that the collector refused part of a batch.
    partly: bool,
    /// What failed in the last pass, as it said it.
    failed: Option<String>,
}

impl Voice {
    /// What was said last of the trouble of a signal.
    fn of(&mut self, signal: Signal) -> &mut Option<Trouble> {
        match signal {
            Signal::Traces => &mut self.traces,
            Signal::Metrics => &mut self.metrics,
        }
    }

    /// Says the trouble of a signal where it is not the one said last of it.
    fn trouble(
        &mut self,
        signal: Signal,
        trouble: Trouble,
        say: &mut dyn Say,
        said: impl FnOnce() -> Said,
    ) {
        let last = self.of(signal);
        if *last != Some(trouble) {
            *last = Some(trouble);
            say.say(&said());
        }
    }

    /// The collector answered a post of a signal: says that the export caught up with it where it
    /// was in trouble.
    fn reached(&mut self, signal: Signal, say: &mut dyn Say) {
        if self.of(signal).take().is_some() {
            say.say(&Said::CaughtUp { signal });
        }
    }

    /// The collector took a batch, refusing `refused` of its items.
    fn taken(&mut self, refused: u64, say: &mut dyn Say) {
        if refused == 0 {
            self.partly = false;
        } else if !self.partly {
            self.partly = true;
            say.say(&Said::Partly { refused });
        }
    }

    /// A pass failed.
    fn failed(&mut self, why: String, say: &mut dyn Say) {
        if self.failed.as_ref() != Some(&why) {
            say.say(&Said::Failed { why: why.clone() });
            self.failed = Some(why);
        }
    }

    /// A pass did not fail.
    fn passed(&mut self) {
        self.failed = None;
    }
}

/// The first time of the metrics after `now`: the time `since` and a whole number of intervals.
fn measure_after(since: Timestamp, now: Timestamp, interval: Duration) -> Timestamp {
    let every = interval.as_millis().max(1);
    let gone = now.since(since).map_or(0, Duration::as_millis);
    let wait = (gone / every).saturating_add(1).saturating_mul(every);
    Duration::from_millis(wait).map_or(Timestamp::MAX, |wait| later(since, wait))
}

/// The traces with the spans of a batch alone.
fn only(traces: &[Trace], spans: &[(TraceId, SpanId)]) -> Vec<Trace> {
    let spans: BTreeSet<&(TraceId, SpanId)> = spans.iter().collect();
    traces
        .iter()
        .map(|trace| Trace {
            run: trace.run,
            id: trace.id,
            spans: trace
                .spans
                .iter()
                .filter(|span| spans.contains(&(trace.id, span.id)))
                .cloned()
                .collect(),
        })
        .filter(|trace| !trace.spans.is_empty())
        .collect()
}

#[cfg(test)]
mod tests;
