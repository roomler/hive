//! The status line of Claude Code: the JSON that the harness hands its status line command, read
//! into a reading of the status of its session (`session.status_read`).
//!
//! The page "Customize your status line" of the documentation of Claude Code
//! (<https://code.claude.com/docs/en/statusline>), read on 2026-12-14, gives the fields. The status
//! line is the one input of a session by hand that states the harness's version (`version`), and
//! the one that states the limits of the account (`rate_limits`). The recorded sessions of
//! releases 2.1.332 and 2.1.346 show both.
//!
//! The input comes as Hive's own command (`hive statusline --profile <key>`) posts it: an object
//! `{"profile":"<key>","status":<the harness's JSON, as it came>}`, so that the key of the profile
//! that setup wrote reaches the adapter with what the harness reported. An object that is no such
//! envelope is read as the harness's JSON alone, with no profile.
//!
//! Each input gives one reading, under a made id, with the status line as the one writer of the
//! kind ([`crate::versions::writers`]):
//!
//! | Fact | From |
//! |---|---|
//! | `harness_version` | `version` |
//! | `model` | `model.id` |
//! | `effort` | `effort.level` |
//! | `harness_cost` | `cost.total_cost_usd`, read as the decimal it is written as, never as a float |
//! | `context` | the sum of `input_tokens`, `cache_creation_input_tokens` and `cache_read_input_tokens` of `context_window.current_usage`; none where it is null, as before the first answer, or all zeros, as after a compaction |
//! | `context_window` | `context_window.context_window_size` |
//! | `limits` | each window of `rate_limits` that stands: `five_hour` as the five-hour window, `seven_day` as the weekly one, any other by its key, such as `spend_limit`; its `used_percentage` times 10,000 in parts per million, a share past the whole held at the whole, and `resets_at` in seconds of Unix time; the empty list where `rate_limits` is absent |
//! | `cache` | `prompt_cache`: warm with `expires_at` in seconds and the lifetime of its `ttl`, such as `5m` or `1h`, or cold |
//! | `profile` | the envelope's `profile` |
//!
//! Every fact but `limits` is optional and stands by itself: a key that is absent, or of another
//! form than the reading takes, leaves its fact out and no other. The reading takes no other key:
//! no path, no name of the session, no style and no text that the person sees. A window that the
//! harness dropped, as it drops one whose reset time has passed, is not in the reading, which says
//! nothing of it.
//!
//! The version gives the token of a tested version ([`Observed::tested`]), or
//! [`Warning::Untested`], or [`Warning::NoVersion`]: the status line is observed whatever its
//! version, and steered never. The input names its session in [`Observed::seen`], with the folder
//! of its `cwd`.

use std::collections::BTreeMap;

use hive_adapter::{Cx, Declaration, Observed, Seen, Skipped, Tree, Warning};
use hive_core::account::{LimitReading, LimitWindow, Share};
use hive_core::clock::draw;
use hive_core::cost::{CacheLifetime, Count, Money};
use hive_core::event::session::{CacheReading, StatusRead};
use hive_core::event::workspace::Folder;
use hive_core::event::{Event, EventFields, EventId, Source};
use hive_core::id::{ExternalId, ProfileKey};
use hive_core::placement::DialSetting;
use hive_core::time::{Duration, Timestamp};
use serde::Deserialize;
use serde_json::value::RawValue;

use crate::versions;

/// Why an input that is no JSON of the status line is skipped.
pub const NOT_A_STATUS: Skipped = Skipped::Unreadable {
    what: "an input that does not read as the input of the status line of Claude Code",
};

/// Why an input of the status line that names no session is skipped: a reading is of a session.
pub const NO_SESSION: Skipped = Skipped::Unreadable {
    what: "a status that names no session",
};

/// Why the profile of an envelope that is no key of a profile is left out of its reading.
pub const NO_PROFILE: Skipped = Skipped::Unreadable {
    what: "the profile of a status, which is no key of a profile",
};

/// The envelope in which Hive's own command posts the harness's JSON, with the key of the profile
/// that setup wrote into the command.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    #[serde(default)]
    profile: Option<serde_json::Value>,
    status: StatusInput,
}

/// The input of the status line: the keys that Hive reads.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct StatusInput {
    /// The harness's version, such as `2.1.332`.
    #[serde(default, deserialize_with = "lenient")]
    pub version: Option<String>,
    /// The harness's id of the session.
    #[serde(default, deserialize_with = "lenient")]
    pub session_id: Option<String>,
    /// The folder of the session.
    #[serde(default, deserialize_with = "lenient")]
    pub cwd: Option<String>,
    /// The model.
    #[serde(default, deserialize_with = "lenient")]
    pub model: Option<Model>,
    /// The effort.
    #[serde(default, deserialize_with = "lenient")]
    pub effort: Option<Effort>,
    /// What the harness counts of the session's cost.
    #[serde(default, deserialize_with = "lenient")]
    pub cost: Option<Cost>,
    /// The context window.
    #[serde(default, deserialize_with = "lenient")]
    pub context_window: Option<ContextWindow>,
    /// The limits of the account, where the harness knows them.
    #[serde(default, deserialize_with = "lenient")]
    pub rate_limits: Option<RateLimits>,
    /// The state of the prompt cache.
    #[serde(default, deserialize_with = "lenient")]
    pub prompt_cache: Option<PromptCache>,
}

/// `model`.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
pub struct Model {
    /// The model's id.
    #[serde(default, deserialize_with = "lenient")]
    pub id: Option<String>,
}

/// `effort`.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
pub struct Effort {
    /// The level, such as `high`.
    #[serde(default, deserialize_with = "lenient")]
    pub level: Option<String>,
}

/// `cost`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Cost {
    /// The session's cost in dollars, as the harness reckons it, as the number is written.
    #[serde(default)]
    pub total_cost_usd: Option<Box<RawValue>>,
}

/// `context_window`.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
pub struct ContextWindow {
    /// The size of the window, in tokens.
    #[serde(default, deserialize_with = "lenient")]
    pub context_window_size: Option<u64>,
    /// What the last request used, or none before the first answer.
    #[serde(default, deserialize_with = "lenient")]
    pub current_usage: Option<Usage>,
}

/// `context_window.current_usage`.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
pub struct Usage {
    /// The tokens of input that no cache held.
    #[serde(default, deserialize_with = "lenient")]
    pub input_tokens: Option<u64>,
    /// The tokens written to the cache.
    #[serde(default, deserialize_with = "lenient")]
    pub cache_creation_input_tokens: Option<u64>,
    /// The tokens read from the cache.
    #[serde(default, deserialize_with = "lenient")]
    pub cache_read_input_tokens: Option<u64>,
}

/// `rate_limits`: each window by the key that the harness gives it, as it is written.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(transparent)]
pub struct RateLimits(pub BTreeMap<String, Box<RawValue>>);

/// One window of a limit.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Window {
    /// The share used, in per cent, as the number is written: from 0 to 100, or above for a
    /// limit of spending.
    #[serde(default)]
    pub used_percentage: Option<Box<RawValue>>,
    /// When the window resets, in seconds of Unix time.
    #[serde(default, deserialize_with = "lenient")]
    pub resets_at: Option<i64>,
}

/// `prompt_cache`.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
pub struct PromptCache {
    /// Whether the cache holds the context.
    #[serde(default, deserialize_with = "lenient")]
    pub warm: Option<bool>,
    /// When it goes cold, in seconds of Unix time.
    #[serde(default, deserialize_with = "lenient")]
    pub expires_at: Option<i64>,
    /// How long an entry lives, such as `5m` or `1h`.
    #[serde(default, deserialize_with = "lenient")]
    pub ttl: Option<String>,
}

/// A value of the form `T`, or `None` where the value is of another form: a key of another form
/// leaves out its fact and no other.
///
/// The value is taken as it is written and read again from its text, so that a number inside it
/// that the reading takes as written, such as a cost, keeps its every digit.
fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let raw = Box::<RawValue>::deserialize(deserializer)?;
    Ok(serde_json::from_str(raw.get()).ok())
}

/// The events of one input of the status line.
pub fn observe(declaration: &Declaration, bytes: &[u8], cx: &Cx<'_>) -> Observed {
    let mut observed = Observed::default();
    // An input is an object; a list would read as a status of no keys.
    if bytes.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
        observed.skipped.push(NOT_A_STATUS);
        return observed;
    }
    let (profile, input) = match serde_json::from_slice::<Envelope>(bytes) {
        Ok(envelope) => (envelope.profile, envelope.status),
        Err(_) => match serde_json::from_slice::<StatusInput>(bytes) {
            Ok(input) => (None, input),
            Err(_) => {
                observed.skipped.push(NOT_A_STATUS);
                return observed;
            }
        },
    };
    match versions::reported(input.version.as_deref()) {
        Some(version) => match declaration.tested(&version) {
            Ok(tested) => observed.tested = Some(tested),
            Err(untested) => observed.warnings.push(Warning::Untested(untested.version)),
        },
        None => observed.warnings.push(Warning::NoVersion),
    }
    let Some(session) = input.session_id.as_deref() else {
        observed.skipped.push(NO_SESSION);
        return observed;
    };
    let Ok(session) = ExternalId::from_reported(session) else {
        observed.skipped.push(Skipped::BadId {
            what: "the harness's id of the session",
        });
        return observed;
    };
    let tree = cx.known.session(&session).unwrap_or_else(|| {
        Tree::by_hand(
            &declaration.harness,
            declaration.session_ids,
            cx.node,
            &session,
        )
    });
    let profile = match profile {
        None | Some(serde_json::Value::Null) => None,
        Some(named) => {
            let key = match named {
                serde_json::Value::String(key) => ProfileKey::try_from(key).ok(),
                _ => None,
            };
            if key.is_none() {
                observed.skipped.push(NO_PROFILE);
            }
            key
        }
    };
    let read = reading(&input, profile);
    match draw(cx.clock, cx.entropy) {
        Ok(draw) => {
            let fields = EventFields {
                id: draw.id(EventId::new),
                at: cx.clock.now(),
                node: cx.node,
                source: Source::StatusLine,
                run: Some(tree.run),
                agent: Some(tree.agent),
                session: Some(tree.session),
                turn: None,
                actor: None,
                data: read.into(),
            };
            match Event::new(fields) {
                Ok(event) => observed.events.push(event),
                Err(_) => observed.skipped.push(Skipped::Unreadable {
                    what: "a status whose reading breaks a rule of its kind",
                }),
            }
        }
        Err(_) => observed.skipped.push(Skipped::NoId {
            what: "a reading of a status",
        }),
    }
    let folder = input
        .cwd
        .as_deref()
        .and_then(|cwd| Folder::new(cwd).ok())
        .map(|folder| {
            let workspace = folder.workspace(cx.node);
            (folder, workspace)
        });
    observed.with_seen(vec![Seen::new(tree.session, session, folder)])
}

/// The reading of a status, by the table of the module doc.
fn reading(input: &StatusInput, profile: Option<ProfileKey>) -> StatusRead {
    let dial = |text: Option<&String>| text.and_then(|text| DialSetting::from_reported(text).ok());
    let window = input.context_window.as_ref();
    StatusRead {
        harness_version: input
            .version
            .as_deref()
            .and_then(|version| ExternalId::from_reported(version).ok()),
        model: dial(input.model.as_ref().and_then(|model| model.id.as_ref())),
        effort: dial(
            input
                .effort
                .as_ref()
                .and_then(|effort| effort.level.as_ref()),
        ),
        harness_cost: input
            .cost
            .as_ref()
            .and_then(|cost| cost.total_cost_usd.as_ref())
            .and_then(|raw| Money::from_dollars(raw.get()).ok()),
        context: window
            .and_then(|window| window.current_usage.as_ref())
            .and_then(context),
        context_window: window
            .and_then(|window| window.context_window_size)
            .and_then(|size| Count::<1>::new(size).ok()),
        limits: input.rate_limits.as_ref().map(limits).unwrap_or_default(),
        cache: input.prompt_cache.as_ref().and_then(cache),
        profile,
    }
}

/// The tokens in the context: what the last request read, from the cache or not, and wrote to
/// it. `None` where every count is zero, as after a compaction, or none stands.
fn context(usage: &Usage) -> Option<Count> {
    let counts = [
        usage.input_tokens,
        usage.cache_creation_input_tokens,
        usage.cache_read_input_tokens,
    ];
    if counts.iter().all(Option::is_none) {
        return None;
    }
    let sum = counts
        .iter()
        .flatten()
        .try_fold(0_u64, |sum, count| sum.checked_add(*count))?;
    if sum == 0 {
        return None;
    }
    Count::new(sum).ok()
}

/// Each window of the limits that reads, once each, in the order of their keys. A window whose key
/// is no external id, or
/// whose share does not read, is left out, and so is one under the key `weekly`, which would name
/// the weekly window that Hive knows a second way.
fn limits(limits: &RateLimits) -> Vec<LimitReading> {
    let mut read: Vec<LimitReading> = Vec::new();
    for (key, value) in &limits.0 {
        let window = match key.as_str() {
            "five_hour" => LimitWindow::FiveHour {},
            "seven_day" => LimitWindow::Weekly {},
            "weekly" => continue,
            other => match ExternalId::from_reported(other) {
                Ok(name) => LimitWindow::Reported { name },
                Err(_) => continue,
            },
        };
        let Ok(reading) = serde_json::from_str::<Window>(value.get()) else {
            continue;
        };
        let Some(used) = reading
            .used_percentage
            .as_ref()
            .and_then(|raw| per_million(raw.get()))
        else {
            continue;
        };
        if read.iter().any(|kept| kept.window == window) {
            continue;
        }
        read.push(LimitReading {
            window,
            used: Share::at_most_whole(used),
            resets_at: reading.resets_at.and_then(seconds),
        });
    }
    read
}

/// A percentage, as the number is written, in parts per million: times 10,000, rounded to the
/// nearest part, a half up. The number is read by the one decimal reader of the core, that of an
/// amount of money, which never passes through a float, so one text gives one share on every
/// machine: an amount of `p` dollars is `p` times a million micro-dollars, rounded to a whole
/// one, and a hundredth of that is `p` per cent in parts per million. A sign is no decimal of that
/// reader, so a share below nothing is not read.
fn per_million(text: &str) -> Option<u64> {
    let millionths = Money::from_dollars(text).ok()?.micros();
    Some(millionths.checked_add(50)? / 100)
}

/// A time in seconds of Unix time.
fn seconds(seconds: i64) -> Option<Timestamp> {
    Timestamp::from_unix_millis(seconds.checked_mul(1_000)?).ok()
}

/// The state of the prompt cache, where the input says whether it is warm.
fn cache(cache: &PromptCache) -> Option<CacheReading> {
    match cache.warm? {
        true => Some(CacheReading::Warm {
            expires_at: cache.expires_at.and_then(seconds),
            lifetime: cache.ttl.as_deref().and_then(lifetime),
        }),
        false => Some(CacheReading::Cold {}),
    }
}

/// The lifetime of an entry of the cache, as the harness writes it: a whole number and a unit of
/// `s`, `m` or `h`, such as `5m` or `1h`.
fn lifetime(ttl: &str) -> Option<CacheLifetime> {
    let unit = ttl.chars().last()?;
    let number: u64 = ttl.strip_suffix(unit)?.parse().ok()?;
    let millis = match unit {
        's' => number.checked_mul(1_000)?,
        'm' => number.checked_mul(60_000)?,
        'h' => number.checked_mul(3_600_000)?,
        _ => return None,
    };
    CacheLifetime::new(Duration::from_millis(millis).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use hive_adapter::{Adapter, Cx, Input, Known, Observed, Seen, Skipped, Tree, Warning};
    use hive_core::account::{LimitReading, LimitWindow, Share};
    use hive_core::clock::{Entropy, NoEntropy, SeededEntropy, SimulatedClock};
    use hive_core::cost::{CacheLifetime, Count, Money};
    use hive_core::event::session::{CacheReading, StatusRead};
    use hive_core::event::workspace::Folder;
    use hive_core::event::{Data, Event, KindName, Source};
    use hive_core::id::{ExternalId, NodeId, ProfileKey, RANDOM_BYTES, SessionId};
    use hive_core::placement::DialSetting;
    use hive_core::spine::EndCause;
    use hive_core::time::{Duration, Timestamp};
    use serde_json::{Value, json};

    use super::{NO_PROFILE, NO_SESSION, NOT_A_STATUS};
    use crate::adapter::{ClaudeCode, declaration};

    /// The time of the clock of the tests: 2030-01-01T00:00:00Z.
    const START_MS: i64 = 1_893_456_000_000;

    /// The harness's id of the session of the tests, invented.
    const SESSION: &str = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60";

    /// The key of the profile that setup wrote into the command, invented.
    const PROFILE: &str = "9c41d07be2a6f358";

    fn start() -> Timestamp {
        Timestamp::from_unix_millis(START_MS).unwrap()
    }

    fn node() -> NodeId {
        NodeId::new(start(), [7; RANDOM_BYTES])
    }

    /// Hive launched no session, ended none and holds the start of none.
    struct Nothing;

    impl Known for Nothing {
        fn session(&self, _: &ExternalId) -> Option<Tree> {
            None
        }

        fn ended(&self, _: SessionId) -> Option<EndCause> {
            None
        }

        fn started(&self, _: SessionId) -> bool {
            false
        }
    }

    /// A source of randomness that has none.
    struct Empty;

    impl Entropy for Empty {
        fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
            Err(NoEntropy)
        }
    }

    /// The first reading of a session, in the form that both recordings show: no `prompt_id`,
    /// no `session_name`, no `prompt_cache` and no `rate_limits`, and `current_usage` and
    /// `used_percentage` null.
    fn first() -> Value {
        json!({
            "session_id": SESSION,
            "transcript_path": "~/.claude/projects/-work-shop/0f6c1a52.jsonl",
            "cwd": "/work/shop",
            "scratchpad_dir": "~/.claude/scratchpad/0f6c1a52",
            "effort": {"level": "medium"},
            "model": {"id": "a-model", "display_name": "A Model"},
            "workspace": {"current_dir": "/work/shop", "project_dir": "/work/shop", "added_dirs": []},
            "version": "2.1.332",
            "output_style": {"name": "default"},
            "cost": {"total_cost_usd": 0, "total_duration_ms": 7300, "total_api_duration_ms": 0, "total_lines_added": 0, "total_lines_removed": 0},
            "context_window": {"total_input_tokens": 0, "total_output_tokens": 0, "context_window_size": 1_000_000, "current_usage": null, "used_percentage": null, "remaining_percentage": null},
            "exceeds_200k_tokens": false,
            "fast_mode": false,
            "thinking": {"enabled": true},
        })
    }

    /// A later reading, with the usage of the last request, the cache, and one window of the
    /// limits.
    fn later() -> Value {
        let mut later = first();
        later["prompt_id"] = json!("5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36");
        later["session_name"] = json!("Find the two places");
        later["cost"]["total_cost_usd"] = json!(0.9272168);
        later["context_window"]["current_usage"] = json!({
            "input_tokens": 2,
            "output_tokens": 61,
            "cache_creation_input_tokens": 380,
            "cache_read_input_tokens": 56_493,
        });
        later["context_window"]["used_percentage"] = json!(6);
        later["prompt_cache"] = json!({
            "warm": true,
            "caching_observed": true,
            "ttl": "1h",
            "expires_at": 1_893_459_600,
            "requests": 7,
            "hit_ratio": 0.85,
        });
        later["rate_limits"] =
            json!({"seven_day": {"used_percentage": 30, "resets_at": 1_894_000_000}});
        later
    }

    /// The envelope of Hive's own command around a status.
    fn envelope(status: &Value) -> Value {
        json!({"profile": PROFILE, "status": status})
    }

    fn observed_with(input: &Value, entropy: &dyn Entropy) -> Observed {
        let bytes = serde_json::to_vec(input).unwrap();
        let clock = SimulatedClock::new(start());
        let cx = Cx::new(node(), &clock, entropy, &Nothing);
        ClaudeCode::observing()
            .observe(Input::new(&Source::StatusLine, &bytes), &cx)
            .unwrap()
    }

    fn observed(input: &Value) -> Observed {
        observed_with(input, &SeededEntropy::new(7))
    }

    /// The one reading of an input, where it gave one and skipped nothing.
    fn reading(observed: &Observed) -> (&Event, &StatusRead) {
        assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
        reading_kept(observed)
    }

    /// The one reading of an input, whatever it skipped.
    fn reading_kept(observed: &Observed) -> (&Event, &StatusRead) {
        let [event] = observed.events.as_slice() else {
            panic!("{:?}", observed.events);
        };
        let Data::SessionStatusRead(read) = &event.data else {
            panic!("{:?}", event.data);
        };
        (event, read)
    }

    fn seconds(seconds: i64) -> Timestamp {
        Timestamp::from_unix_millis(seconds * 1_000).unwrap()
    }

    fn by_hand() -> Tree {
        let declared = declaration();
        Tree::by_hand(
            &declared.harness,
            declared.session_ids,
            node(),
            &ExternalId::from_reported(SESSION).unwrap(),
        )
    }

    #[test]
    fn the_status_line_is_the_one_writer_of_its_readings() {
        assert_eq!(
            crate::versions::writers()
                .unkeyed
                .get(&KindName::of::<StatusRead>()),
            Some(&Source::StatusLine)
        );
        assert_eq!(
            declaration()
                .writers
                .unkeyed
                .get(&KindName::of::<StatusRead>()),
            Some(&Source::StatusLine),
            "the declaration names it"
        );
    }

    #[test]
    fn the_first_reading_states_what_the_harness_knows_at_the_start() {
        let observed = observed(&envelope(&first()));
        let (event, read) = reading(&observed);
        let tree = by_hand();
        assert_eq!(
            (event.run, event.agent, event.session, event.turn),
            (Some(tree.run), Some(tree.agent), Some(tree.session), None)
        );
        assert_eq!(
            (&event.source, event.at, event.actor.as_ref()),
            (&Source::StatusLine, start(), None)
        );
        assert!(
            !event.id.is_derived(),
            "a made id, the status line its writer"
        );
        assert_eq!(
            *read,
            StatusRead {
                harness_version: Some(ExternalId::from_reported("2.1.332").unwrap()),
                model: Some(DialSetting::from_reported("a-model").unwrap()),
                effort: Some(DialSetting::from_reported("medium").unwrap()),
                harness_cost: Some(Money::ZERO),
                context: None,
                context_window: Some(Count::new(1_000_000).unwrap()),
                limits: Vec::new(),
                cache: None,
                profile: Some(ProfileKey::try_from(PROFILE.to_owned()).unwrap()),
            }
        );
        let folder = Folder::new("/work/shop").unwrap();
        assert_eq!(
            observed.seen,
            [Seen::new(
                tree.session,
                ExternalId::from_reported(SESSION).unwrap(),
                Some((folder.clone(), folder.workspace(node())))
            )]
        );
    }

    #[test]
    fn the_recorded_status_line_reads_its_version_and_limits() {
        let observed = observed(&envelope(&later()));
        let (_, read) = reading(&observed);
        assert!(observed.tested.is_some(), "2.1.332 is tested");
        assert!(observed.warnings.is_empty());
        assert_eq!(
            read.harness_cost,
            Some(Money::from_micros(927_217).unwrap())
        );
        assert_eq!(read.context, Some(Count::new(2 + 380 + 56_493).unwrap()));
        assert_eq!(
            read.limits,
            [LimitReading {
                window: LimitWindow::Weekly {},
                used: Share::per_million(300_000).unwrap(),
                resets_at: Some(seconds(1_894_000_000)),
            }]
        );
        assert_eq!(
            read.cache,
            Some(CacheReading::Warm {
                expires_at: Some(seconds(1_893_459_600)),
                lifetime: Some(
                    CacheLifetime::new(Duration::from_millis(3_600_000).unwrap()).unwrap()
                ),
            })
        );
        let text = format!("{observed:?}");
        assert!(
            !text.contains("Find the two places"),
            "the name of the session is not read"
        );
    }

    #[test]
    fn a_dropped_window_is_not_in_the_reading() {
        let mut both = later();
        both["rate_limits"] = json!({
            "five_hour": {"used_percentage": 12.5, "resets_at": 1_893_470_000},
            "seven_day": {"used_percentage": 30, "resets_at": 1_894_000_000},
        });
        let windows = |input: &Value| -> Vec<LimitWindow> {
            reading(&observed(input))
                .1
                .limits
                .iter()
                .map(|limit| limit.window.clone())
                .collect()
        };
        assert_eq!(
            windows(&both),
            [LimitWindow::FiveHour {}, LimitWindow::Weekly {}]
        );
        let used = reading(&observed(&both)).1.limits[0].used;
        assert_eq!(used, Share::per_million(125_000).unwrap(), "12.5 per cent");
        // The five-hour window reset and the harness dropped it: the next reading names the
        // weekly one alone, and says nothing of the other.
        let mut dropped = both.clone();
        dropped["rate_limits"]
            .as_object_mut()
            .unwrap()
            .remove("five_hour");
        assert_eq!(windows(&dropped), [LimitWindow::Weekly {}]);
        for gone in [json!({}), Value::Null, json!("none")] {
            let mut none = both.clone();
            none["rate_limits"] = gone.clone();
            assert_eq!(windows(&none), [], "{gone}");
        }
        let mut unread = both;
        unread["rate_limits"]["five_hour"]["used_percentage"] = Value::Null;
        unread["rate_limits"]["weekly"] = json!({"used_percentage": 1, "resets_at": 1});
        assert_eq!(
            windows(&unread),
            [LimitWindow::Weekly {}],
            "a window whose share does not read is left out, and so is one that would name the weekly window twice"
        );
    }

    #[test]
    fn a_share_past_the_whole_is_the_whole() {
        let mut spent = later();
        spent["rate_limits"] = json!({
            "seven_day": {"used_percentage": 100, "resets_at": 1_894_000_000},
            "spend_limit": {"used_percentage": 250.5, "resets_at": 1_895_000_000},
        });
        let observed = observed(&spent);
        let limits = &reading(&observed).1.limits;
        assert_eq!(
            limits
                .iter()
                .map(|limit| (&limit.window, limit.used))
                .collect::<Vec<_>>(),
            [
                (&LimitWindow::Weekly {}, Share::WHOLE),
                (
                    &LimitWindow::Reported {
                        name: ExternalId::from_reported("spend_limit").unwrap()
                    },
                    Share::WHOLE
                ),
            ]
        );
    }

    #[test]
    fn a_reading_after_a_compaction_says_no_context() {
        let mut compacted = later();
        compacted["context_window"]["current_usage"] = json!({
            "input_tokens": 0,
            "output_tokens": 0,
            "cache_creation_input_tokens": 0,
            "cache_read_input_tokens": 0,
        });
        assert_eq!(reading(&observed(&compacted)).1.context, None);
        compacted["context_window"]["current_usage"]["cache_read_input_tokens"] = json!(12);
        assert_eq!(
            reading(&observed(&compacted)).1.context,
            Some(Count::new(12).unwrap())
        );
    }

    #[test]
    fn a_status_without_its_envelope_is_read_with_no_profile() {
        let bare = observed(&later());
        let wrapped = observed(&envelope(&later()));
        let (_, bare) = reading(&bare);
        let (_, wrapped) = reading(&wrapped);
        assert_eq!(bare.profile, None);
        assert_eq!(
            StatusRead {
                profile: None,
                ..wrapped.clone()
            },
            *bare
        );
        for odd in [json!("~/.claude"), json!(7), json!(PROFILE.to_uppercase())] {
            let observed = observed(&json!({"profile": odd, "status": later()}));
            assert_eq!(observed.skipped, [NO_PROFILE], "{odd}");
            let (_, read) = reading_kept(&observed);
            assert_eq!(read.profile, None, "the reading stands without its profile");
        }
    }

    #[test]
    fn a_status_is_observed_whatever_its_version_and_steered_never() {
        let mut newer = later();
        newer["version"] = json!("9.0.0");
        let observed = observed(&newer);
        assert_eq!(observed.events.len(), 1);
        assert!(observed.tested.is_none());
        assert!(matches!(
            observed.warnings.as_slice(),
            [Warning::Untested(_)]
        ));
        let mut none = later();
        none.as_object_mut().unwrap().remove("version");
        let observed = super::observe(
            &declaration(),
            &serde_json::to_vec(&none).unwrap(),
            &Cx::new(
                node(),
                &SimulatedClock::new(start()),
                &SeededEntropy::new(7),
                &Nothing,
            ),
        );
        assert_eq!(observed.warnings, [Warning::NoVersion]);
        assert_eq!(observed.events.len(), 1);
        assert!(observed.ask.is_none());
    }

    #[test]
    fn a_status_that_names_no_session_or_is_none_is_skipped_with_why() {
        let mut nameless = later();
        nameless.as_object_mut().unwrap().remove("session_id");
        assert_eq!(observed(&nameless).skipped, [NO_SESSION]);
        let mut long = later();
        long["session_id"] = json!("s".repeat(ExternalId::MAX_LEN + 1));
        assert_eq!(
            observed(&long).skipped,
            [Skipped::BadId {
                what: "the harness's id of the session"
            }]
        );
        for bytes in [&b"not JSON"[..], b"[]", b"7"] {
            let clock = SimulatedClock::new(start());
            let entropy = SeededEntropy::new(7);
            let cx = Cx::new(node(), &clock, &entropy, &Nothing);
            let observed = super::observe(&declaration(), bytes, &cx);
            assert_eq!(observed.skipped, [NOT_A_STATUS]);
            assert!(observed.events.is_empty() && observed.seen.is_empty());
        }
        let starved = observed_with(&later(), &Empty);
        assert!(starved.events.is_empty());
        assert_eq!(
            starved.skipped,
            [Skipped::NoId {
                what: "a reading of a status"
            }]
        );
    }

    #[test]
    fn a_key_of_another_form_leaves_out_its_fact_and_no_other() {
        let whole = reading(&observed(&later())).1.clone();
        for (key, odd) in [
            ("model", json!("a-model")),
            ("effort", json!(3)),
            ("cost", json!("free")),
            ("prompt_cache", json!(true)),
        ] {
            let mut input = later();
            input[key] = odd;
            let observed = observed(&input);
            let read = reading(&observed).1;
            let mut expected = whole.clone();
            match key {
                "model" => expected.model = None,
                "effort" => expected.effort = None,
                "cost" => expected.harness_cost = None,
                _ => expected.cache = None,
            }
            assert_eq!(*read, expected, "{key}");
        }
    }
}
