//! Where the reading of a transcript goes on from: what a part needs of the parts before it.
//!
//! A part needs to know how many lines came before it, whether the start of the session is written,
//! the time of the first line of the session's own file that stated one, the mode of permissions
//! whose event was written last and the mode that waits for a time to be written, the version that
//! the transcript last named, the prompt of the turn that stands, the requests whose first line it
//! read last, so that a later line of one of them writes nothing again, the calls that wait for
//! their result, with their tools, which the decision on a result names, and the calls of `Agent`
//! that wait for theirs, with the time of the call and the type of worker that it asked for, which
//! the start of the worker that the result names takes. A call of `Agent` is held once, among the
//! calls of `Agent`, and the decision on its result names the tool `Agent`. In the file of a worker
//! it needs whether the start of the worker is written, and the time of the first line of the worker
//! that stated one. It needs no byte of the file: the follower of the daemon keeps where it read to
//! in the file, and hands whole lines.
//!
//! The reading of a transcript is one walk over its lines whose whole state is a [`Position`], and
//! the position is held to its bounds after every line ([`Position::bound`]), in one pass as in
//! parts. So a transcript read in parts cut at any lines gives the events of one pass, and the
//! resume of a part is the position after its last line, written out.
//!
//! The resume is written `v1:l=<lines>`, then `q=<lines>`, `s=1`, `t=<milliseconds>`, `m=<mode>`,
//! `w=<mode>`,
//! `d=<session>=<how>`, `v=<version>`, `p=<prompt>`, `h=1`, `r=<request>=<digest>:..` and
//! `c=<call>=<tool>:..` and `a=<call>=<milliseconds>[=<type>]:..`, each after a `,` and only
//! where it holds something. In the file of a worker `b=<milliseconds>` and `e=1` come after `t`, the
//! time of the first line of the worker and its start. A mode, a session, a version, a prompt, a
//! request, a call, a tool and
//! a type are written as the harness wrote them, and only where they are 1 to 64 letters, digits,
//! `-`, `_` and `.`, but that a type may hold a `:` between two such runs, as the type of an
//! agent of a plugin does, and is written with `=` for each `:`; a value of any other text is not
//! remembered, in one pass as in parts, which
//! costs at most a second event of a mode, a turn started twice under one id, a decision, a lineage
//! or the start of a worker that is not written, or a worker started under the name of no type. It holds no folder, no
//! host and no user, and no text of a line.

use hive_adapter::Resume;
use hive_core::time::Timestamp;

/// The most requests that a resume remembers: a line of a request comes within a few lines of its
/// first.
pub const REQUESTS: usize = 8;

/// The most calls that wait for their result that a resume remembers, the latest, and as many
/// calls of `Agent`.
pub const CALLS: usize = 16;

/// The longest value that a resume remembers, in characters.
pub const VALUE_MOST: usize = 64;

/// The form of the resumes that this module writes.
const FORM: &str = "v1:";

/// Where a reading stands after a part.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Position {
    /// The whole lines read so far.
    pub lines: u64,
    /// The lines of a file read before it was cut or replaced, read again now: up to this line a
    /// line gives its keyed events again, under the ids they had, and no event with a made id.
    pub quiet_until: u64,
    /// Whether the start of the session is written, or was known to Hive, so that no later line
    /// writes it again.
    pub started: bool,
    /// The time of the first line of the session's own file that stated one, which is the time of
    /// the session's start: written as milliseconds since 1970.
    pub begun: Option<Timestamp>,
    /// Whether the start of the worker of a worker's own file is written, so that no later line
    /// writes it again.
    pub worker_started: bool,
    /// The time of the first line of a worker that stated one, which is the time of the start that
    /// its own file writes: written as milliseconds since 1970.
    pub worker_begun: Option<Timestamp>,
    /// The mode of permissions whose event was written last, or that a line read quietly named.
    pub mode: Option<String>,
    /// A mode that a line which states no time named, whose event waits for the next line that
    /// states one.
    pub waiting: Option<String>,
    /// The earlier session that a `derived-from` line named, with how the session came from it
    /// (`forked`, or `cleared`, whose report names no earlier session), whose report waits for the
    /// next line that states a time.
    pub lineage: Option<(String, String)>,
    /// The version that the transcript last named.
    pub version: Option<String>,
    /// The prompt of the turn that stands: a line of the same prompt starts no turn again.
    pub prompt: Option<String>,
    /// Whether the person is written as who prompted that turn.
    pub prompted: bool,
    /// The ids of the last requests whose first line was read, each with the digest of its usage,
    /// oldest first, at most [`REQUESTS`].
    pub requests: Vec<(String, String)>,
    /// The calls that wait for their result, each with its tool, oldest first, at most [`CALLS`].
    pub calls: Vec<(String, String)>,
    /// The calls of `Agent` that wait for their result, oldest first, at most [`CALLS`].
    pub launches: Vec<Launch>,
}

/// A call of `Agent` that waits for its result, which names the worker that it started.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Launch {
    /// The harness's id of the call.
    pub call: String,
    /// The time of the line of the call.
    pub at: Timestamp,
    /// The type of worker that the call asked for, where it named one that the resume keeps.
    pub kind: Option<String>,
}

/// Whether a value keeps to the characters of a resume: 1 to [`VALUE_MOST`] letters, digits, `-`,
/// `_` and `.`.
pub fn keeps(value: &str) -> bool {
    (1..=VALUE_MOST).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// A value that the resume can keep, or nothing.
fn kept(value: &str) -> Option<String> {
    keeps(value).then(|| value.to_owned())
}

/// A type of worker that the resume can keep, or nothing: 1 to [`VALUE_MOST`] characters, runs that
/// keep to the characters of a resume with a `:` between two of them, as `plugin:agent`.
fn kept_kind(kind: &str) -> Option<String> {
    (kind.len() <= VALUE_MOST && kind.split(':').all(keeps)).then(|| kind.to_owned())
}

impl Position {
    /// The resume of this position, whose text is never longer than a resume may be, as
    /// [`Position::bound`] holds it.
    pub fn resume(&self) -> Option<Resume> {
        Resume::new(self.text())
    }

    /// The position written out.
    fn text(&self) -> String {
        let mut text = format!("{FORM}l={}", self.lines);
        let mut field = |key: &str, value: &str| {
            text.push(',');
            text.push_str(key);
            text.push('=');
            text.push_str(value);
        };
        if self.quiet_until > 0 {
            field("q", &self.quiet_until.to_string());
        }
        if self.started {
            field("s", "1");
        }
        if let Some(begun) = self.begun {
            field("t", &begun.unix_millis().to_string());
        }
        if let Some(begun) = self.worker_begun {
            field("b", &begun.unix_millis().to_string());
        }
        if self.worker_started {
            field("e", "1");
        }
        if let Some(mode) = &self.mode {
            field("m", mode);
        }
        if let Some(waiting) = &self.waiting {
            field("w", waiting);
        }
        if let Some((session, how)) = &self.lineage {
            field("d", &format!("{session}={how}"));
        }
        if let Some(version) = &self.version {
            field("v", version);
        }
        if let Some(prompt) = &self.prompt {
            field("p", prompt);
        }
        if self.prompted {
            field("h", "1");
        }
        let pairs = |pairs: &[(String, String)]| {
            pairs
                .iter()
                .map(|(one, two)| format!("{one}={two}"))
                .collect::<Vec<_>>()
                .join(":")
        };
        if !self.requests.is_empty() {
            field("r", &pairs(&self.requests));
        }
        if !self.calls.is_empty() {
            field("c", &pairs(&self.calls));
        }
        if !self.launches.is_empty() {
            let launches: Vec<String> = self
                .launches
                .iter()
                .map(|launch| {
                    let mut one = format!("{}={}", launch.call, launch.at.unix_millis());
                    if let Some(kind) = &launch.kind {
                        one.push('=');
                        one.push_str(&kind.replace(':', "="));
                    }
                    one
                })
                .collect();
            field("a", &launches.join(":"));
        }
        text
    }

    /// The position that a resume of this adapter holds, `None` where it is not one.
    pub fn of(resume: &Resume) -> Option<Self> {
        let text = resume.as_str().strip_prefix(FORM)?;
        let mut position = Self::default();
        let mut keys = Vec::new();
        for field in text.split(',') {
            let (key, value) = field.split_once('=')?;
            if keys.contains(&key) {
                return None;
            }
            keys.push(key);
            let flag = || (value == "1").then_some(true);
            let pairs = || -> Option<Vec<(String, String)>> {
                value
                    .split(':')
                    .map(|pair| {
                        let (one, two) = pair.split_once('=')?;
                        Some((kept(one)?, kept(two)?))
                    })
                    .collect()
            };
            let millis = |value: &str| -> Option<Timestamp> {
                let millis = Some(value)
                    .filter(|value| value.bytes().all(|byte| byte.is_ascii_digit()))?
                    .parse()
                    .ok()?;
                Timestamp::from_unix_millis(millis).ok()
            };
            match key {
                "l" => position.lines = value.parse().ok()?,
                "q" => position.quiet_until = value.parse().ok()?,
                "s" => position.started = flag()?,
                "t" => position.begun = Some(millis(value)?),
                "b" => position.worker_begun = Some(millis(value)?),
                "e" => position.worker_started = flag()?,
                "m" => position.mode = Some(kept(value)?),
                "w" => position.waiting = Some(kept(value)?),
                "d" => {
                    let (session, how) = value.split_once('=')?;
                    position.lineage = Some((kept(session)?, kept(how)?));
                }
                "v" => position.version = Some(kept(value)?),
                "p" => position.prompt = Some(kept(value)?),
                "h" => position.prompted = flag()?,
                "r" => position.requests = pairs()?,
                "c" => position.calls = pairs()?,
                "a" => {
                    position.launches = value
                        .split(':')
                        .map(|one| {
                            let mut parts = one.split('=');
                            let call = kept(parts.next()?)?;
                            let at = millis(parts.next()?)?;
                            let kind = parts.collect::<Vec<_>>().join(":");
                            let kind = match kind.as_str() {
                                "" if !one.ends_with('=') => None,
                                kind => Some(kept_kind(kind)?),
                            };
                            Some(Launch { call, at, kind })
                        })
                        .collect::<Option<_>>()?;
                }
                _ => return None,
            }
        }
        (keys.first() == Some(&"l")).then_some(position)
    }

    /// Sets the time of the session's start, from the first line of its own file that states one:
    /// a later line changes it no more.
    pub fn set_begun(&mut self, at: Timestamp) {
        self.begun.get_or_insert(at);
    }

    /// Sets the time of the start of the worker of a worker's own file, from the first line of the
    /// worker that states one: a later line changes it no more.
    pub fn set_worker_begun(&mut self, at: Timestamp) {
        self.worker_begun.get_or_insert(at);
    }

    /// The mode that stands: the one that waits, or else the one written last.
    pub fn standing(&self) -> Option<&str> {
        self.waiting.as_deref().or(self.mode.as_deref())
    }

    /// Sets the mode whose event was written, where the resume can keep it, and else none, and
    /// lets go of the one that waited.
    pub fn set_mode(&mut self, mode: &str) {
        self.mode = kept(mode);
        self.waiting = None;
    }

    /// Sets the mode that waits for a time, where the resume can keep it and it is not the one
    /// written last, and else none.
    pub fn set_waiting(&mut self, mode: &str) {
        self.waiting = kept(mode).filter(|mode| self.mode.as_ref() != Some(mode));
    }

    /// Sets the earlier session whose report waits for a time, where the resume can keep it and
    /// the word of how, and else none.
    pub fn set_lineage(&mut self, session: &str, how: &str) {
        self.lineage = kept(session).zip(kept(how));
    }

    /// Sets the version that the transcript last named, where the resume can keep it, and else
    /// none.
    pub fn set_version(&mut self, version: &str) {
        self.version = kept(version);
    }

    /// Sets the prompt of the turn that stands, where the resume can keep it, and else none.
    pub fn set_prompt(&mut self, prompt: &str) {
        self.prompt = kept(prompt);
        self.prompted = false;
    }

    /// The digest of the usage of a request whose first line was read, where it is remembered.
    pub fn request(&self, request: &str) -> Option<&str> {
        self.requests
            .iter()
            .find(|(id, _)| id == request)
            .map(|(_, digest)| digest.as_str())
    }

    /// Remembers a request whose first line was read, with the digest of its usage.
    pub fn add_request(&mut self, request: &str, digest: &str) {
        if let (Some(request), Some(digest)) = (kept(request), kept(digest)) {
            self.requests.push((request, digest));
        }
    }

    /// Remembers a call that waits for its result, with its tool.
    pub fn add_call(&mut self, call: &str, tool: &str) {
        if let (Some(call), Some(tool)) = (kept(call), kept(tool)) {
            self.calls.retain(|(id, _)| *id != call);
            self.calls.push((call, tool));
        }
    }

    /// The tool of a call that waits for its result, which the result ends.
    pub fn end_call(&mut self, call: &str) -> Option<String> {
        let at = self.calls.iter().position(|(id, _)| id == call)?;
        Some(self.calls.remove(at).1)
    }

    /// Remembers a call of `Agent` that waits for its result, with the time of its line and the
    /// type of worker that it asked for, where the resume can keep the call; the type where the
    /// resume can keep it, and else none.
    pub fn add_launch(&mut self, call: &str, at: Timestamp, kind: Option<&str>) {
        if let Some(call) = kept(call) {
            self.launches.retain(|launch| launch.call != call);
            self.launches.push(Launch {
                call,
                at,
                kind: kind.and_then(kept_kind),
            });
        }
    }

    /// The call of `Agent` that waits for its result, which the result ends.
    pub fn end_launch(&mut self, call: &str) -> Option<Launch> {
        let at = self
            .launches
            .iter()
            .position(|launch| launch.call == call)?;
        Some(self.launches.remove(at))
    }

    /// Holds the position to its bounds: at most [`REQUESTS`] requests, [`CALLS`] calls and
    /// [`CALLS`] calls of `Agent`, the latest, and a resume no longer than a resume may be, for
    /// which it lets go of the oldest requests first, then of the oldest calls and then of the
    /// oldest calls of `Agent`. The reading does it after every line.
    ///
    /// A request let go of costs no event: a later line of it is read as its first and writes its
    /// events again under their derived ids, which the store holds once, and a usage of that line
    /// that differs from the first is then not skipped as [`OTHER_USAGE`](super::OTHER_USAGE). A
    /// call let go of costs the decision on its result, skipped as [`NO_TOOL`](super::NO_TOOL), and
    /// a call of `Agent` let go of costs the end of its worker as well, and the start at the time of
    /// the call, skipped as [`NO_LAUNCH`](super::NO_LAUNCH): the worker's own file starts it then, at
    /// its first line. That is the limit that remains: with the ids of the lengths
    /// that the harness gives, 30 characters for a call and 28 for a request, of a session whose
    /// resume names its start, mode, version and prompt, a resume holds 15 calls of `Agent` in
    /// flight that ask for a type of 15 characters, beside no other call and no request, and lets
    /// go of the oldest beyond them; 12 such calls leave room for 4 requests.
    pub fn bound(&mut self) {
        let over = self.requests.len().saturating_sub(REQUESTS);
        self.requests.drain(..over);
        let over = self.calls.len().saturating_sub(CALLS);
        self.calls.drain(..over);
        let over = self.launches.len().saturating_sub(CALLS);
        self.launches.drain(..over);
        while self.text().len() > Resume::MAX_LEN {
            if !self.requests.is_empty() {
                self.requests.remove(0);
            } else if !self.calls.is_empty() {
                self.calls.remove(0);
            } else if !self.launches.is_empty() {
                self.launches.remove(0);
            } else {
                break;
            }
        }
    }

    /// The position from which a transcript that was cut or replaced is read again from its
    /// first line: the lines read before are read quietly, giving their keyed events again and no
    /// event with a made id, and nothing else of before is kept.
    pub fn again(&self) -> Self {
        Self {
            quiet_until: self.lines.max(self.quiet_until),
            ..Self::default()
        }
    }
}

/// The resume with which a transcript that was cut or replaced is read again from its first line,
/// from the resume of the part read last ([`Position::again`]). `None` where no part was read, or
/// where the resume is not one of this adapter: then the transcript is read again as new.
pub fn again(resume: Option<&Resume>) -> Option<Resume> {
    Position::of(resume?)?.again().resume()
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::config;
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn a_position_reads_back_from_its_resume() {
        let position = Position {
            lines: 136,
            ..Position::default()
        };
        let resume = position.resume().unwrap();
        assert_eq!(resume.as_str(), "v1:l=136");
        assert_eq!(Position::of(&resume), Some(position));
        let full = Position {
            lines: 80,
            quiet_until: 40,
            started: true,
            begun: Some(Timestamp::from_unix_millis(1_894_003_200_553).unwrap()),
            worker_started: true,
            worker_begun: Some(Timestamp::from_unix_millis(1_894_003_200_600).unwrap()),
            mode: Some("acceptEdits".into()),
            waiting: Some("plan".into()),
            lineage: Some((
                "00aa0a00-0aa0-0a00-a0a0-a0a0a0aa0a01".into(),
                "forked".into(),
            )),
            version: Some("2.1.332".into()),
            prompt: Some("000aa0a0-aaa0-0a00-a0aa-0aa0a00a00a6".into()),
            prompted: true,
            requests: vec![
                ("req_1".into(), "0a1b2c3d".into()),
                ("req_2".into(), "ffffffff".into()),
            ],
            calls: vec![
                ("toolu_1".into(), "Read".into()),
                ("toolu_2".into(), "mcp__notes__find".into()),
            ],
            launches: vec![
                Launch {
                    call: "toolu_3".into(),
                    at: Timestamp::from_unix_millis(1_894_003_201_000).unwrap(),
                    kind: Some("general-purpose".into()),
                },
                Launch {
                    call: "toolu_4".into(),
                    at: Timestamp::from_unix_millis(1_894_003_202_000).unwrap(),
                    kind: None,
                },
                Launch {
                    call: "toolu_5".into(),
                    at: Timestamp::from_unix_millis(1_894_003_203_000).unwrap(),
                    kind: Some("review-kit:code-reviewer".into()),
                },
            ],
        };
        let resume = full.resume().unwrap();
        assert_eq!(
            resume.as_str(),
            "v1:l=80,q=40,s=1,t=1894003200553,b=1894003200600,e=1,m=acceptEdits,w=plan,d=00aa0a00-0aa0-0a00-a0a0-a0a0a0aa0a01=forked,v=2.1.332,p=000aa0a0-aaa0-0a00-a0aa-0aa0a00a00a6,h=1,r=req_1=0a1b2c3d:req_2=ffffffff,c=toolu_1=Read:toolu_2=mcp__notes__find,a=toolu_3=1894003201000=general-purpose:toolu_4=1894003202000:toolu_5=1894003203000=review-kit=code-reviewer"
        );
        assert_eq!(Position::of(&resume), Some(full));
    }

    #[test]
    fn a_resume_of_another_form_is_none() {
        for text in [
            "lines=3",
            "v2:l=3",
            "v1:q=3",
            "v1:l=3,l=4",
            "v1:l=x",
            "v1:l=3,z=1",
            "v1:l=3,s=2",
            "v1:l=3,w=",
            "v1:l=3,r=req_1",
            "v1:l=3,c=toolu_1=",
            "v1:l=3,m=",
            "v1:l=3,d=s-1",
            "v1:l=3,d=s-1=",
            "v1:l=3,d=s-1=a=b",
            "v1:l=3,t=",
            "v1:l=3,t=-1",
            "v1:l=3,t=1.5",
            "v1:l=3,t=99999999999999999",
            "v1:l=3,a=toolu_1",
            "v1:l=3,a=toolu_1=x",
            "v1:l=3,a=toolu_1=1=",
            "v1:l=3,a=toolu_1=1=a=",
            "v1:l=3,a=toolu_1=1==b",
        ] {
            let resume = Resume::new(text.to_owned()).unwrap();
            assert_eq!(Position::of(&resume), None, "{text}");
        }
    }

    #[test]
    fn a_value_out_of_the_characters_of_a_resume_is_not_remembered() {
        let mut position = Position::default();
        position.set_mode("plan:auto");
        position.set_version(&"9".repeat(VALUE_MOST + 1));
        position.set_prompt("a prompt");
        position.add_request("req=1", "00000000");
        position.add_call("toolu_1", "a tool");
        position.set_lineage("a session", "forked");
        position.add_launch("toolu 2", Timestamp::MIN, Some("dev"));
        assert_eq!(position, Position::default());
        for kind in ["plugin dev", "plugin::dev", ":dev", "plugin:", "plugin=dev"] {
            position.add_launch("toolu_2", Timestamp::MIN, Some(kind));
            assert_eq!(
                position.end_launch("toolu_2").map(|launch| launch.kind),
                Some(None),
                "{kind}"
            );
        }
        position.add_launch("toolu_2", Timestamp::MIN, Some("plugin:dev"));
        assert_eq!(
            position.end_launch("toolu_2").map(|launch| launch.kind),
            Some(Some("plugin:dev".into())),
            "the type of an agent of a plugin is kept"
        );
        assert_eq!(position.end_launch("toolu_2"), None);
        position.set_mode("plan");
        position.add_call("toolu_1", "Read");
        assert_eq!(position.mode.as_deref(), Some("plan"));
        assert_eq!(position.end_call("toolu_1").as_deref(), Some("Read"));
        assert_eq!(position.end_call("toolu_1"), None);
    }

    #[test]
    fn a_position_is_held_to_its_bounds() {
        let mut position = Position::default();
        for at in 0..20 {
            position.add_request(&format!("req_{at}"), "00000000");
            position.add_call(&format!("toolu_{at}"), "Read");
        }
        position.bound();
        assert_eq!(position.requests.len(), REQUESTS);
        assert_eq!(position.requests[0].0, "req_12");
        assert_eq!(position.calls.len(), CALLS);
        assert_eq!(position.calls[0].0, "toolu_4");
        let long = "x".repeat(VALUE_MOST);
        for at in 0..CALLS {
            position.add_call(&format!("{}{at:02}", &long[2..]), &long);
        }
        position.bound();
        assert!(position.resume().is_some(), "{}", position.text().len());
        assert!(position.calls.len() < CALLS);
        assert!(
            position.requests.is_empty(),
            "the oldest requests are let go of before any call"
        );
    }

    /// A position of a session that names its start, its mode, its version and its prompt, with
    /// `requests` requests and then `launches` calls of `Agent` in flight, each id of the length
    /// that the harness gives it and each call asking for a type of 15 characters.
    fn in_flight(requests: usize, launches: usize) -> Position {
        let mut position = Position {
            lines: 12_345,
            started: true,
            begun: Some(Timestamp::from_unix_millis(1_894_003_200_553).unwrap()),
            mode: Some("bypassPermissions".into()),
            version: Some("2.1.347".into()),
            prompt: Some("000aa0a0-aaa0-0a00-a0aa-0aa0a00a00a6".into()),
            prompted: true,
            ..Position::default()
        };
        for at in 0..requests {
            position.add_request(&format!("req_011CW{at:0>19}"), "0a1b2c3d");
        }
        for at in 0..launches {
            let millis = 1_894_003_201_000 + i64::try_from(at).unwrap();
            let call = format!("toolu_01{at:0>22}");
            assert_eq!(call.len(), 30);
            position.add_launch(
                &call,
                Timestamp::from_unix_millis(millis).unwrap(),
                Some("general-purpose"),
            );
            position.bound();
        }
        position
    }

    #[test]
    fn the_calls_of_agent_in_flight_are_kept_before_the_requests_to_the_bound_that_the_doc_names() {
        let twelve = in_flight(REQUESTS, 12);
        assert_eq!(twelve.launches.len(), 12, "{}", twelve.text());
        assert_eq!(twelve.requests.len(), 4, "{}", twelve.text());
        assert_eq!(twelve.requests[0].0, format!("req_011CW{:0>19}", 4));
        let fifteen = in_flight(REQUESTS, 15);
        assert_eq!(fifteen.launches.len(), 15, "{}", fifteen.text());
        assert!(fifteen.requests.is_empty());
        let sixteen = in_flight(REQUESTS, 16);
        assert_eq!(sixteen.launches.len(), 15, "{}", sixteen.text());
        assert_eq!(sixteen.launches[0].call, format!("toolu_01{:0>22}", 1));
        assert!(sixteen.resume().is_some());
    }

    #[test]
    fn a_transcript_read_again_keeps_nothing_but_how_far_it_was_read() {
        let resume = Resume::new("v1:l=80,q=20,s=1,t=1,m=plan,p=pr-1,r=req_1=00000000".into());
        let again = again(resume.as_ref()).unwrap();
        assert_eq!(again.as_str(), "v1:l=0,q=80");
        let twice = super::again(Some(&again)).unwrap();
        assert_eq!(twice.as_str(), "v1:l=0,q=80");
        assert_eq!(super::again(None), None);
        assert_eq!(super::again(Resume::new("lines=3".into()).as_ref()), None);
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn every_bounded_position_reads_back_from_its_resume(
            lines in any::<u64>(),
            quiet_until in any::<u64>(),
            flags in any::<(bool, bool, bool)>(),
            begun in proptest::option::of(0..=4_102_444_800_000_i64),
            worker_begun in proptest::option::of(0..=4_102_444_800_000_i64),
            values in proptest::collection::vec(proptest::option::of("[A-Za-z0-9_.-]{1,64}"), 5),
            requests in proptest::collection::vec(("[A-Za-z0-9_-]{1,64}", "[0-9a-f]{8}"), 0..12),
            calls in proptest::collection::vec(("[A-Za-z0-9_-]{1,64}", "[A-Za-z0-9_-]{1,64}"), 0..20),
            launches in proptest::collection::vec(
                ("[A-Za-z0-9_-]{1,64}", 0..=4_102_444_800_000_i64, proptest::option::of("[A-Za-z0-9_.-]{1,31}(:[A-Za-z0-9_.-]{1,32})?")),
                0..20,
            ),
        ) {
            let mut position = Position {
                lines,
                quiet_until,
                started: flags.0,
                begun: begun.map(|millis| Timestamp::from_unix_millis(millis).unwrap_or(Timestamp::MIN)),
                worker_started: flags.2,
                worker_begun: worker_begun.map(|millis| Timestamp::from_unix_millis(millis).unwrap_or(Timestamp::MIN)),
                mode: values[0].clone(),
                waiting: values[3].clone(),
                lineage: values[4].clone().map(|session| (session, String::from("cleared"))),
                version: values[1].clone(),
                prompt: values[2].clone(),
                prompted: flags.1,
                requests,
                calls,
                launches: launches
                    .into_iter()
                    .map(|(call, millis, kind)| Launch {
                        call,
                        at: Timestamp::from_unix_millis(millis).unwrap_or(Timestamp::MIN),
                        kind,
                    })
                    .collect(),
            };
            position.bound();
            let resume = position.resume();
            prop_assert!(resume.is_some(), "{}", position.text());
            let resume = resume.unwrap_or_else(|| unreachable!());
            prop_assert_eq!(Position::of(&resume), Some(position));
        }
    }
}
