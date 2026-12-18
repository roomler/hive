//! Where the reading of a transcript goes on from: what a part needs of the parts before it.
//!
//! A part needs to know how many lines came before it, whether the start of the session is written,
//! the time of the first line of the session's own file that stated one, the mode of permissions
//! whose event was written last and the mode that waits for a time to be written, the version that
//! the transcript last named, the prompt of the turn that stands, the requests whose first line it
//! read last, so that a later line of one of them writes nothing again, and the calls that wait for
//! their result, with their tools, which the decision on a result names. It needs no byte of the
//! file: the follower of the daemon keeps where it read to in the file, and hands whole lines.
//!
//! The reading of a transcript is one walk over its lines whose whole state is a [`Position`], and
//! the position is held to its bounds after every line ([`Position::bound`]), in one pass as in
//! parts. So a transcript read in parts cut at any lines gives the events of one pass, and the
//! resume of a part is the position after its last line, written out.
//!
//! The resume is written `v1:l=<lines>`, then `q=<lines>`, `s=1`, `t=<milliseconds>`, `m=<mode>`,
//! `w=<mode>`,
//! `d=<session>=<how>`, `v=<version>`, `p=<prompt>`, `h=1`, `r=<request>=<digest>:..` and
//! `c=<call>=<tool>:..`, each after a `,` and only where it holds something. A mode, a session, a
//! version, a prompt, a request, a call and a tool are written as the harness wrote them, and only
//! where they are 1 to 64 letters, digits, `-`, `_` and `.`; a value of any other text is not
//! remembered, in one pass as in parts, which costs at most a second event of a mode, a turn
//! started twice under one id, a decision or a lineage that is not written. It holds no folder, no
//! host and no user, and no text of a line.

use hive_adapter::Resume;
use hive_core::time::Timestamp;

/// The most requests that a resume remembers: a line of a request comes within a few lines of its
/// first.
pub const REQUESTS: usize = 8;

/// The most calls that wait for their result that a resume remembers, the latest.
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
            match key {
                "l" => position.lines = value.parse().ok()?,
                "q" => position.quiet_until = value.parse().ok()?,
                "s" => position.started = flag()?,
                "t" => {
                    let millis = Some(value)
                        .filter(|value| value.bytes().all(|byte| byte.is_ascii_digit()))?
                        .parse()
                        .ok()?;
                    position.begun = Some(Timestamp::from_unix_millis(millis).ok()?);
                }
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

    /// Holds the position to its bounds: at most [`REQUESTS`] requests and [`CALLS`] calls, the
    /// latest, and a resume no longer than a resume may be, for which it lets go of the oldest
    /// calls and then of the oldest requests. The reading does it after every line.
    pub fn bound(&mut self) {
        let over = self.requests.len().saturating_sub(REQUESTS);
        self.requests.drain(..over);
        let over = self.calls.len().saturating_sub(CALLS);
        self.calls.drain(..over);
        while self.text().len() > Resume::MAX_LEN {
            if !self.calls.is_empty() {
                self.calls.remove(0);
            } else if !self.requests.is_empty() {
                self.requests.remove(0);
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
        };
        let resume = full.resume().unwrap();
        assert_eq!(
            resume.as_str(),
            "v1:l=80,q=40,s=1,t=1894003200553,m=acceptEdits,w=plan,d=00aa0a00-0aa0-0a00-a0a0-a0a0a0aa0a01=forked,v=2.1.332,p=000aa0a0-aaa0-0a00-a0aa-0aa0a00a00a6,h=1,r=req_1=0a1b2c3d:req_2=ffffffff,c=toolu_1=Read:toolu_2=mcp__notes__find"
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
        assert_eq!(position, Position::default());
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
            flags in any::<(bool, bool)>(),
            begun in proptest::option::of(0..=4_102_444_800_000_i64),
            values in proptest::collection::vec(proptest::option::of("[A-Za-z0-9_.-]{1,64}"), 5),
            requests in proptest::collection::vec(("[A-Za-z0-9_-]{1,64}", "[0-9a-f]{8}"), 0..12),
            calls in proptest::collection::vec(("[A-Za-z0-9_-]{1,64}", "[A-Za-z0-9_-]{1,64}"), 0..20),
        ) {
            let mut position = Position {
                lines,
                quiet_until,
                started: flags.0,
                begun: begun.map(|millis| Timestamp::from_unix_millis(millis).unwrap_or(Timestamp::MIN)),
                mode: values[0].clone(),
                waiting: values[3].clone(),
                lineage: values[4].clone().map(|session| (session, String::from("cleared"))),
                version: values[1].clone(),
                prompt: values[2].clone(),
                prompted: flags.1,
                requests,
                calls,
            };
            position.bound();
            let resume = position.resume();
            prop_assert!(resume.is_some(), "{}", position.text());
            let resume = resume.unwrap_or_else(|| unreachable!());
            prop_assert_eq!(Position::of(&resume), Some(position));
        }
    }
}
