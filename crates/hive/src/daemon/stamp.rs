//! The stamp of a hook: the time it ran and a seed, which the shim draws when the harness calls it
//! and keeps with a hook that it spools, as block B09 decided for an input that comes again (#9).
//!
//! The daemon observes a stamped hook with a clock that says the time of the stamp
//! ([`StampClock`]) and a source of randomness that draws from the seed ([`StampEntropy`]), so the
//! ids that one input makes are the same however often it is observed: sent, refused for a busy
//! daemon, spooled and sent again. What Hive took before a take can change what the input makes,
//! so the stamp names the input as well, and the daemon takes an input once, by its stamp
//! (`taken.rs`). A hook without a stamp, from a shim of an older build, is observed with the clock
//! and the randomness of the daemon, as the walking skeleton observed it, and taken each time it
//! comes.
//!
//! The seed is 16 bytes that the shim draws from the system's randomness for each hook, so no two
//! hooks share one and no two nodes draw one sequence: the reason of the rule of `hive_core::clock`
//! that a source of the binary is never a generator from a seed holds for each seed. A draw is the
//! first ten bytes of `HMAC-SHA256(seed, "hive-stamp" | n)` for the n-th draw, through the one HMAC
//! of the contract (`hive_api::contract::proof::hmac_sha256`), and passes `check_entropy`.
//!
//! The header is [`STAMP`]: `<unix milliseconds>.<32 hexadecimal digits of the seed>`. A header
//! that does not read, or that is given twice, is `400 bad_parameter` with the name of the header.

use core::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use hive_api::contract::proof::hmac_sha256;
use hive_core::clock::{Clock, Entropy, NoEntropy};
use hive_core::id::RANDOM_BYTES;
use hive_core::time::Timestamp;

/// The header of the stamp of a hook.
pub const STAMP: &str = "Hive-Stamp";

/// The bytes of a seed.
pub const SEED_BYTES: usize = 16;

/// The stamp of one hook.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Stamp {
    /// When the shim ran, by the clock of its node.
    pub at: Timestamp,
    /// The seed that the shim drew.
    pub seed: [u8; SEED_BYTES],
}

/// A header of the stamp that does not read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BadStamp(pub String);

impl fmt::Display for BadStamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the header {STAMP} does not read: {}", self.0)
    }
}

impl std::error::Error for BadStamp {}

impl Stamp {
    /// The stamp of the headers of a request, `None` where it has none.
    pub fn read(headers: &[(&str, &str)]) -> Result<Option<Self>, BadStamp> {
        let mut given = headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(STAMP))
            .map(|(_, value)| *value);
        match (given.next(), given.next()) {
            (None, _) => Ok(None),
            (Some(_), Some(_)) => Err(BadStamp("it is given twice".to_owned())),
            (Some(text), None) => Self::parse(text).map(Some),
        }
    }

    /// The stamp of the text of its header: each part as [`Stamp::text`] writes it, the time in
    /// decimal digits without a sign or a leading zero, and the seed in 32 hexadecimal digits in
    /// lower case.
    pub fn parse(text: &str) -> Result<Self, BadStamp> {
        let bad = |why: &str| BadStamp(why.to_owned());
        let (millis, seed) = text
            .split_once('.')
            .ok_or_else(|| bad("it is no <unix milliseconds>.<seed>"))?;
        let digits = !millis.is_empty() && millis.bytes().all(|byte| byte.is_ascii_digit());
        if !digits || (millis.len() > 1 && millis.starts_with('0')) {
            return Err(bad(
                "its time is no number of milliseconds as the stamp writes it",
            ));
        }
        let at = millis
            .parse::<i64>()
            .ok()
            .and_then(|millis| Timestamp::from_unix_millis(millis).ok())
            .ok_or_else(|| bad("its time is no time that Hive keeps"))?;
        let hex = |byte: u8| match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            _ => None,
        };
        if seed.len() != 2 * SEED_BYTES {
            return Err(bad("its seed is no 32 hexadecimal digits"));
        }
        let mut bytes = [0; SEED_BYTES];
        for (byte, pair) in bytes.iter_mut().zip(seed.as_bytes().chunks(2)) {
            let (Some(high), Some(low)) = (hex(pair[0]), hex(pair[1])) else {
                return Err(bad("its seed is no 32 hexadecimal digits in lower case"));
            };
            *byte = (high << 4) | low;
        }
        Ok(Self { at, seed: bytes })
    }

    /// The text of its header, which [`Stamp::parse`] reads back.
    pub fn text(&self) -> String {
        let hex: String = self.seed.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("{}.{hex}", self.at.unix_millis())
    }
}

/// The clock and the source of randomness with which a hook is observed and taken: those of its
/// stamp, or the daemon's own for a hook without one (the module doc).
pub enum Sources<'a> {
    /// Those of the stamp.
    Stamped(StampClock, StampEntropy),
    /// The daemon's own.
    Daemon(&'a dyn Clock, &'a dyn Entropy),
}

impl<'a> Sources<'a> {
    /// The sources of a hook with `stamp`, where `clock` and `entropy` are the daemon's own.
    pub fn of(stamp: Option<Stamp>, clock: &'a dyn Clock, entropy: &'a dyn Entropy) -> Self {
        match stamp {
            Some(stamp) => Self::Stamped(StampClock(stamp.at), StampEntropy::of(stamp.seed)),
            None => Self::Daemon(clock, entropy),
        }
    }

    /// The clock.
    pub fn clock(&self) -> &dyn Clock {
        match self {
            Self::Stamped(clock, _) => clock,
            Self::Daemon(clock, _) => *clock,
        }
    }

    /// The source of randomness, which each draw moves on.
    pub fn entropy(&self) -> &dyn Entropy {
        match self {
            Self::Stamped(_, entropy) => entropy,
            Self::Daemon(_, entropy) => *entropy,
        }
    }
}

/// The clock of a stamped hook: the time of its stamp, always.
#[derive(Clone, Copy, Debug)]
pub struct StampClock(pub Timestamp);

impl Clock for StampClock {
    fn now(&self) -> Timestamp {
        self.0
    }
}

/// The source of randomness of a stamped hook: draws from its seed, the n-th draw the same for the
/// same seed.
#[derive(Debug)]
pub struct StampEntropy {
    seed: [u8; SEED_BYTES],
    drawn: AtomicU64,
}

impl StampEntropy {
    /// The source of a seed, before its first draw.
    pub fn of(seed: [u8; SEED_BYTES]) -> Self {
        Self {
            seed,
            drawn: AtomicU64::new(0),
        }
    }
}

impl Entropy for StampEntropy {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        let n = self.drawn.fetch_add(1, Ordering::Relaxed);
        let mut message = b"hive-stamp".to_vec();
        message.extend_from_slice(&n.to_le_bytes());
        let mac = hmac_sha256(&self.seed, &message);
        let mut bytes = [0; RANDOM_BYTES];
        bytes.copy_from_slice(&mac[..RANDOM_BYTES]);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use hive_adapter::{Adapter, Cx, Input, Known, Tree as SessionTree};
    use hive_claude::adapter::ClaudeCode;
    use hive_core::clock::{SeededEntropy, SimulatedClock, check_entropy, draw};
    use hive_core::event::Source;
    use hive_core::id::{ExternalId, NodeId, PersonId, ProjectId, SessionId};
    use hive_core::spine::EndCause;
    use hive_core::strategy::{config, timestamp};
    use hive_store::contract::{Entry, MemoryStore, Reader as _, Scope, Store as _, StoreId};
    use hive_store::ingest::{Home, Ingest};
    use hive_store::projections::tree::Tree;
    use proptest::prelude::*;

    use super::*;

    /// A seed of the tests.
    fn seed() -> impl Strategy<Value = [u8; SEED_BYTES]> {
        proptest::array::uniform16(any::<u8>())
    }

    fn stamp() -> impl Strategy<Value = Stamp> {
        (timestamp(), seed()).prop_map(|(at, seed)| Stamp { at, seed })
    }

    /// What the daemon knows of the sessions where Hive launched none.
    struct Nothing;

    impl Known for Nothing {
        fn session(&self, _harness_id: &ExternalId) -> Option<SessionTree> {
            None
        }

        fn ended(&self, _session: SessionId) -> Option<EndCause> {
            None
        }

        fn started(&self, _session: SessionId) -> bool {
            false
        }
    }

    /// The input of a hook of Claude Code at `point` of the session `session`, from the work
    /// folder `folder`.
    fn hook(point: &str, session: &str, folder: &str) -> Vec<u8> {
        let more = match point {
            "SessionStart" => format!(r#","cwd":"/work/{folder}","source":"startup""#),
            "SubagentStart" | "SubagentStop" => {
                r#","agent_id":"a1","agent_type":"Explore""#.to_owned()
            }
            _ => r#","reason":"prompt_input_exit""#.to_owned(),
        };
        format!(r#"{{"hook_event_name":"{point}","session_id":"{session}"{more}}}"#).into_bytes()
    }

    /// The daemon of the tests: what a daemon draws when it makes its home and its store, the same
    /// at every start of one home.
    fn home() -> (Home, StoreId) {
        let at = SimulatedClock::new(Timestamp::MIN);
        let entropy = SeededEntropy::new(7);
        let made = || draw(&at, &entropy).expect("seeded entropy draws");
        let home = Home {
            node: made().id(NodeId::new),
            person: made().id(PersonId::new),
            unfiled: made().id(ProjectId::new),
        };
        (home, StoreId::new(made()))
    }

    /// The texts that a hook with `stamp` writes into a new store of the home, observed by the
    /// adapter of Claude Code and taken by the ingest as the hub takes them, where the daemon's own
    /// clock says `now` and its source of randomness is of the seed `of`.
    fn written(input: &[u8], stamp: Option<Stamp>, now: Timestamp, of: u64) -> Vec<String> {
        let (home, store) = home();
        let mut store = MemoryStore::new(store);
        let (clock, entropy) = (SimulatedClock::new(now), SeededEntropy::new(of));
        let sources = Sources::of(stamp, &clock, &entropy);
        let cx = Cx::new(home.node, sources.clock(), sources.entropy(), &Nothing);
        let observed = ClaudeCode::observing()
            .observe(Input::new(&Source::Hook, input), &cx)
            .expect("the adapter reads a hook");
        Ingest::new(home)
            .take(
                observed.events,
                &Tree::default(),
                &mut store,
                sources.clock(),
                sources.entropy(),
            )
            .expect("the ingest takes the events of a hook");
        let read = store
            .reader()
            .read(&Scope::All, None, NonZeroUsize::MIN.saturating_add(255))
            .expect("the store reads");
        read.entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Event(stored) => Some(stored.text.get().to_owned()),
                Entry::Left { .. } => None,
            })
            .collect()
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_stamp_reads_back_from_its_text(stamp in stamp()) {
            prop_assert_eq!(Stamp::parse(&stamp.text()), Ok(stamp));
            let text = stamp.text();
            prop_assert_eq!(Stamp::read(&[("hive-stamp", text.as_str())]), Ok(Some(stamp)));
        }

        #[test]
        fn one_hook_observed_twice_with_its_stamp_gives_the_same_events(
            point in prop_oneof![
                Just("SessionStart"),
                Just("SubagentStart"),
                Just("SubagentStop"),
                Just("SessionEnd"),
            ],
            session in "[a-z0-9-]{1,24}",
            folder in "[a-z]{1,12}",
            stamp in stamp(),
            first_time in (timestamp(), any::<u64>()),
            again in (timestamp(), any::<u64>()),
        ) {
            let input = hook(point, &session, &folder);
            let first = written(&input, Some(stamp), first_time.0, first_time.1);
            prop_assert!(!first.is_empty(), "the hook writes events");
            prop_assert_eq!(
                written(&input, Some(stamp), again.0, again.1),
                first,
                "a hook taken again with its stamp, whatever the daemon's own clock and randomness say then, writes the same events"
            );
        }
    }

    /// The stamp decides what a hook draws: a start of a session that the person started opens a
    /// run of an id drawn at random, which the daemon's own sources draw anew at each coming of a
    /// hook without a stamp, so the property above holds for the stamp and not for a hook that
    /// draws nothing.
    #[test]
    fn a_start_by_hand_draws_the_id_of_its_run_from_its_stamp() {
        let input = hook("SessionStart", "coordinator", "shop");
        let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let later = Timestamp::from_unix_millis(1_893_484_900_000).expect("a time");
        let stamp = Stamp { at, seed: [1; 16] };
        assert_eq!(
            written(&input, Some(stamp), at, 7),
            written(&input, Some(stamp), later, 8)
        );
        assert_ne!(
            written(&input, None, at, 7),
            written(&input, None, later, 8),
            "a hook without a stamp, taken again later, opens another run"
        );
        assert_ne!(
            written(&input, Some(stamp), at, 7),
            written(&input, Some(Stamp { at, seed: [2; 16] }), at, 7),
            "two seeds open two runs"
        );
    }

    #[test]
    fn the_entropy_of_a_stamp_passes_the_check_of_every_source() {
        for seed in [[0; SEED_BYTES], [0xff; SEED_BYTES], *b"hive-stamp-seed!"] {
            assert_eq!(check_entropy(&StampEntropy::of(seed)), Ok(()), "{seed:?}");
        }
    }

    #[test]
    fn a_stamp_that_does_not_read_is_refused_with_why() {
        let seed = "0123456789abcdef0123456789abcdef";
        for text in [
            String::new(),
            "1893484800000".to_owned(),
            format!(".{seed}"),
            format!("01893484800000.{seed}"),
            format!("+1893484800000.{seed}"),
            format!("-1.{seed}"),
            format!("1893484800000.{}", &seed[1..]),
            format!("1893484800000.{seed}0"),
            format!("1893484800000.{}", seed.to_uppercase()),
            format!("1893484800000.{}g", &seed[1..]),
            format!("253402300800000.{seed}"),
            format!("99999999999999999999.{seed}"),
            format!("1893484800000.{seed}.1"),
        ] {
            assert!(Stamp::parse(&text).is_err(), "{text:?} reads as a stamp");
        }
        let text = format!("0.{seed}");
        assert_eq!(
            Stamp::read(&[(STAMP, text.as_str()), ("Hive-STAMP", text.as_str())]),
            Err(BadStamp("it is given twice".to_owned())),
            "a stamp given twice does not read"
        );
        assert_eq!(Stamp::read(&[("Host", "127.0.0.1:1")]), Ok(None));
    }
}
