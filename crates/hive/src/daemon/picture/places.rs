//! The places of a picture: which one is read next, and which one is late, given up, or quiet with the folder above it
//! (the module doc of `picture.rs`, The readers).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_core::place::{Folder, Spelling, System};
use hive_core::time::Timestamp;

use super::asked::{Answer, Lies, NotRead, Own, Question, Read};
use super::last::Lasts;
use super::readers::Idle;
use super::world::By;
use super::{
    AGAIN, FORGOTTEN_AFTER, GIVEN_UP, Known, LANES, LATE, Looked, MISSES, Silent, after, between,
};

/// What is known of the places, and who reads them.
pub(super) struct State {
    system: System,
    /// How long a reading may take before it is late.
    within: Duration,
    pub(super) last: Lasts,
    pub(super) idle: Idle,
    /// How often a reading ended, or came to be late.
    pub(super) turns: u64,
    /// The number of the last wait.
    waits: u64,
    /// The number of the last place, wish, reading or answer.
    pub(super) count: u64,
    keys: HashMap<String, u64>,
    places: BTreeMap<u64, Place>,
    /// The folders to which a link leads, and those on the way, by their keys: each with the place of one such link.
    behind: HashMap<String, (u64, Own)>,
    /// The places that gave no answer when they were asked last, each with the number of that reading.
    misses: BTreeMap<u64, u64>,
    /// The folders below which nothing is asked but one place now and then, by their keys.
    quiet: BTreeMap<String, Quiet>,
    /// The new places below a quiet folder, which are asked beside the lanes.
    fresh: Vec<u64>,
    /// The places that answered in time, and the others, as they wait for a lane.
    lines: [VecDeque<u64>; 2],
    /// How many lanes of each line are taken.
    lanes: [usize; 2],
    /// How many of them by a late reading, for which there was no room beside the lanes.
    stuck: [usize; 2],
    /// How many readings are out beside the lanes: the late ones, those that were given up among them, and those of a
    /// quiet folder.
    late: usize,
    /// How many of them were given up.
    given_up: usize,
    /// How many places a pass waits for.
    awaited: usize,
}

/// What a reading is to bring.
#[derive(Default)]
pub(super) struct Wants {
    /// The number of the last wish to have the whole folder read, where one stands.
    pub(super) whole: Option<u64>,
    pub(super) questions: HashSet<Question>,
}

impl Wants {
    fn is_empty(&self) -> bool {
        self.whole.is_none() && self.questions.is_empty()
    }
}

/// A reading that begins.
pub(super) struct Begun {
    pub(super) place: u64,
    pub(super) number: u64,
    pub(super) own: Own,
    pub(super) link: Option<Own>,
    pub(super) wants: Wants,
}

struct Place {
    own: Own,
    /// The place and each folder above it, the nearest first, where the disk says that it lies. A folder without a
    /// spelling has none.
    above: Vec<Spelling>,
    wants: Wants,
    is_in_line: bool,
    under_way: Option<UnderWay>,
    /// Whether it answered in time when it was read last.
    is_prompt: bool,
    /// Whether its last reading came too late, so that nobody waits for the next one.
    was_late: bool,
    /// Since when it gives no answer.
    silent: Option<Timestamp>,
    /// The number of the last word that a reading of it brought, an answer or why there is none.
    heard: u64,
    /// The number from which on its readings bring no word at all, as at a drive that hangs.
    unheard: Option<u64>,
    /// Before when it is not asked again.
    again: Option<Timestamp>,
    /// The number of its last answer.
    answered: Option<u64>,
    /// The number of the last wish to have the whole folder read that a reading took.
    whole: u64,
    /// The questions of which somebody was told that nobody knows the answer, each with the last pass in which he was.
    missed: HashMap<Question, u64>,
    /// The last pass in which somebody looked at it and was told that nobody knows it.
    looked: Option<u64>,
    /// Whether a link led there when it was read last.
    is_led: bool,
    /// The last pass in which somebody asked for it.
    touched: u64,
    /// Whether a pass waits for it.
    is_awaited: bool,
}

impl Place {
    fn is_below(&self, key: &str) -> bool {
        self.above.iter().any(|above| above.key() == key)
    }

    /// Whether it never gave an answer, and never gave none.
    fn is_new(&self) -> bool {
        self.answered.is_none() && self.silent.is_none()
    }

    /// The line in which it waits.
    fn line(&self) -> usize {
        usize::from(!self.is_prompt)
    }
}

struct UnderWay {
    number: u64,
    began: Timestamp,
    /// The number of the last wait at its begin.
    waits: u64,
    whole: Option<u64>,
    /// The line whose lane it takes, or `None` beside the lanes.
    lane: Option<usize>,
    is_late: bool,
}

/// A folder below which one place alone is asked now and then.
struct Quiet {
    at: Spelling,
    since: Timestamp,
    /// When the next place is asked.
    again: Timestamp,
    /// The place that is to be asked, and then the one that is asked.
    probe: Option<u64>,
    is_asked: bool,
    /// Whether one of them gave no answer, so that nobody waits for the next.
    is_away: bool,
}

/// Whether the time `again` has come, which was set to [`AGAIN`] after a time before. Where it lies further away, the
/// clock was set back since.
fn is_time(again: Timestamp, now: Timestamp) -> bool {
    again <= now || again > after(now, AGAIN)
}

impl State {
    pub(super) fn new(system: System, within: Duration) -> Self {
        Self {
            system,
            within,
            last: Lasts::default(),
            idle: Idle::default(),
            turns: 0,
            waits: 0,
            count: 0,
            keys: HashMap::new(),
            places: BTreeMap::new(),
            behind: HashMap::new(),
            misses: BTreeMap::new(),
            quiet: BTreeMap::new(),
            fresh: Vec::new(),
            lines: Default::default(),
            lanes: [0; 2],
            stuck: [0; 2],
            late: 0,
            given_up: 0,
            awaited: 0,
        }
    }

    /// The place `folder`, whose path came from `by`. It is made where it is new.
    pub(super) fn place(&mut self, folder: &Path, by: By) -> u64 {
        let own = Own::new(self.system, folder, by);
        let key = own.key(self.system);
        if let Some(known) = self.keys.get(&key).copied() {
            return known;
        }
        self.count += 1;
        let id = self.count;
        self.keys.insert(key, id);
        let place = Place {
            above: own.spelt().map_or_else(Vec::new, Spelling::ancestors),
            own,
            wants: Wants::default(),
            is_in_line: false,
            under_way: None,
            is_prompt: false,
            was_late: false,
            silent: None,
            heard: 0,
            unheard: None,
            again: None,
            answered: None,
            whole: 0,
            missed: HashMap::new(),
            looked: None,
            is_led: false,
            touched: self.last.pass,
            is_awaited: false,
        };
        self.places.insert(id, place);
        id
    }

    fn of_mut(&mut self, id: u64) -> &mut Place {
        self.places
            .get_mut(&id)
            .expect("a place is kept while it is known")
    }

    /// The key of the quiet folder in which a place lies.
    fn quiet_above(&self, id: u64) -> Option<&str> {
        if self.quiet.is_empty() {
            return None;
        }
        let mut above = self.places[&id].above.iter().map(Spelling::key);
        above.find(|above| self.quiet.contains_key(*above))
    }

    /// Whether an answer of the place may come without a long wait. One that came too late the last time is not waited for,
    /// and below a folder that is away only a new one is.
    pub(super) fn may_come(&self, id: u64) -> bool {
        let place = &self.places[&id];
        if place.was_late {
            return false;
        }
        let is_fresh = self.fresh.contains(&id);
        let is_asked = is_fresh || place.under_way.is_some();
        let quiet = self.quiet_above(id).map(|key| &self.quiet[key]);
        if quiet.is_some_and(|quiet| quiet.is_away) && !(place.is_new() && is_asked) {
            return false;
        }
        if place.under_way.is_some() {
            return true;
        }
        if place.is_in_line {
            return self.stuck[place.line()] < LANES;
        }
        let is_probed =
            |quiet: &Quiet| quiet.probe.is_some() && (quiet.is_asked || self.late < LATE);
        is_fresh && self.late < LATE || !place.wants.is_empty() && quiet.is_some_and(is_probed)
    }

    /// Whether the place may be asked now.
    fn may_be_asked(&self, id: u64, now: Timestamp) -> bool {
        let place = &self.places[&id];
        place.again.is_none_or(|again| is_time(again, now)) && self.quiet_above(id).is_none()
    }

    /// Puts a place of which something is wanted into its line, where it may be asked.
    fn lines_up(&mut self, id: u64, now: Timestamp) {
        let place = &self.places[&id];
        let is_free = place.under_way.is_none() && !place.is_in_line;
        if place.wants.is_empty() || !is_free || !self.may_be_asked(id, now) {
            return;
        }
        self.of_mut(id).is_in_line = true;
        let line = self.places[&id].line();
        self.lines[line].push_back(id);
    }

    /// Has `question` brought anew, and says whether an answer may come soon.
    pub(super) fn wants(&mut self, id: u64, question: &Question, now: Timestamp) -> bool {
        let questions = &mut self.of_mut(id).wants.questions;
        if !questions.contains(question) {
            questions.insert(question.clone());
        }
        self.lines_up(id, now);
        self.asks_a_new_one(id);
        self.may_come(id)
    }

    /// Has a new place below a quiet folder asked at once, as it may be one that answers beside those that are dead.
    fn asks_a_new_one(&mut self, id: u64) {
        let place = &self.places[&id];
        let is_free = place.is_new() && place.under_way.is_none() && !self.fresh.contains(&id);
        let quiet = self.quiet_above(id).filter(|_| is_free);
        if quiet.is_some_and(|key| self.may_ask_below(key)) {
            self.fresh.push(id);
        }
    }

    /// Has the whole folder read anew. The number of the wish, where an answer may come soon.
    pub(super) fn wants_whole(&mut self, id: u64, now: Timestamp) -> Option<u64> {
        self.count += 1;
        let number = self.count;
        self.of_mut(id).wants.whole = Some(number);
        self.lines_up(id, now);
        self.asks_a_new_one(id);
        self.may_come(id).then_some(number)
    }

    /// Whether whoever wished `number` waits on.
    pub(super) fn may_read(&self, id: u64, number: u64) -> bool {
        self.places[&id].whole < number && self.may_come(id)
    }

    /// What came of the wish `number` for the whole folder.
    pub(super) fn looked(&mut self, id: u64, number: Option<u64>) -> Looked {
        let pass = self.last.pass;
        let place = self.of_mut(id);
        let is_read = number.is_some_and(|number| place.whole >= number);
        match (is_read && place.silent.is_none(), place.answered) {
            (true, _) => Looked::Now,
            (false, Some(_)) => Looked::Before,
            (false, None) => {
                place.looked = Some(pass);
                Looked::Unknown
            }
        }
    }

    /// Notes that somebody asks for the place.
    pub(super) fn touches(&mut self, id: u64) {
        let pass = self.last.pass;
        self.of_mut(id).touched = pass;
    }

    /// Notes that somebody was told that nobody knows an answer to `question`. It is asked again with each pass, where the
    /// place may be asked, and whoever was told is to hear when somebody knows.
    pub(super) fn is_missed(&mut self, id: u64, question: &Question) {
        let pass = self.last.pass;
        self.of_mut(id).missed.insert(question.clone(), pass);
    }

    /// What is known of a question.
    pub(super) fn says(&self, question: &Question) -> Result<Known<Answer>, NotRead> {
        self.last.says(question, |place| self.is_silent(place))
    }

    /// Whether no word at all comes of a place now, neither an answer nor why there is none, so that what the disk said before
    /// counts no more. Below a quiet folder few are asked, and what is so of another one there counts for the place too, until it
    /// is heard itself.
    pub(super) fn is_unheard(&self, id: u64) -> bool {
        let place = &self.places[&id];
        let is_since = |other: &Place| other.unheard.is_some_and(|since| since > place.heard);
        let is_beside = |key: &str| {
            let mut others = self.places.values();
            others.any(|other| is_since(other) && other.is_below(key))
        };
        place.unheard.is_some() || self.quiet_above(id).is_some_and(is_beside)
    }

    /// Whether a place gives no answer now.
    pub(super) fn is_silent(&self, id: u64) -> bool {
        self.places[&id].silent.is_some() || self.quiet_above(id).is_some()
    }

    /// Whether nothing of a place is another than as `count` was the number of the last thing that happened, when it was silent
    /// or not as `was_silent` says: it gave no answer since.
    pub(super) fn is_as_it_was(&self, id: u64, (count, was_silent): (u64, bool)) -> bool {
        let place = self.places.get(&id);
        place.is_some_and(|place| place.answered.is_none_or(|answered| answered <= count))
            && self.is_silent(id) == was_silent
    }

    /// The next place to read, with the line whose lane it takes.
    fn next(&mut self) -> Option<(u64, Option<usize>)> {
        if self.late < LATE {
            for quiet in self.quiet.values_mut() {
                if let Some(probe) = quiet.probe.filter(|_| !quiet.is_asked) {
                    quiet.is_asked = true;
                    return Some((probe, None));
                }
            }
            while let Some(id) = self.fresh.pop() {
                let place = self.places.get(&id);
                // The folder may have answered since, and then the place is in line.
                if place.is_some_and(|place| place.under_way.is_none() && !place.is_in_line) {
                    return Some((id, None));
                }
            }
        }
        let mut free = (0..self.lines.len()).filter(|line| self.lanes[*line] < LANES);
        let line = free.find(|line| !self.lines[*line].is_empty())?;
        let id = self.lines[line].pop_front()?;
        Some((id, Some(line)))
    }

    /// Begins the next reading, where there is one and a reader for it.
    pub(super) fn begins(&mut self, now: Timestamp) -> Option<Begun> {
        let (id, lane) = self.next()?;
        self.count += 1;
        let (number, waits) = (self.count, self.waits);
        match lane {
            Some(line) => self.lanes[line] += 1,
            None => self.late += 1,
        }
        let own = self.places[&id].above.first();
        let link = own.and_then(|own| self.behind.get(own.key()));
        let link = link.filter(|(link, _)| *link != id);
        let link = link.map(|(_, link)| link.clone());
        let place = self.of_mut(id);
        place.is_in_line = false;
        let wants = std::mem::take(&mut place.wants);
        place.under_way = Some(UnderWay {
            number,
            began: now,
            waits,
            whole: wants.whole,
            lane,
            is_late: false,
        });
        Some(Begun {
            place: id,
            number,
            own: place.own.clone(),
            link,
            wants,
        })
    }

    /// Takes that nobody waits longer for the reading of a place. It goes on beside the lanes, where there is room.
    pub(super) fn is_late(&mut self, id: u64, now: Timestamp) {
        self.count += 1;
        let count = self.count;
        let place = self.of_mut(id);
        let Some(reading) = place.under_way.as_mut().filter(|reading| !reading.is_late) else {
            return;
        };
        reading.is_late = true;
        let (number, lane) = (reading.number, reading.lane);
        place.is_prompt = false;
        place.was_late = true;
        place.silent.get_or_insert(now);
        place.unheard.get_or_insert(count);
        self.turns += 1;
        if let Some(line) = lane {
            self.stuck[line] += 1;
            self.leaves_the_lanes();
            if self.stuck[line] == LANES {
                for waits in self.lines[line].clone() {
                    self.settles(waits);
                }
            }
        }
        self.is_a_miss(id, number, now);
        self.settles(id);
    }

    /// Has the late readings go on beside the lanes, as many as there is room for.
    fn leaves_the_lanes(&mut self) {
        if self.stuck == [0; 2] {
            return;
        }
        for place in self.places.values_mut() {
            let late = place.under_way.as_mut().filter(|reading| reading.is_late);
            if self.late < LATE
                && let Some(line) = late.and_then(|reading| reading.lane.take())
            {
                self.lanes[line] -= 1;
                self.stuck[line] -= 1;
                self.late += 1;
            }
        }
    }

    /// Takes that the reading `number` of a place gave no answer: that may say something of the folders above it.
    fn is_a_miss(&mut self, id: u64, number: u64, now: Timestamp) {
        self.misses.insert(id, number);
        let Some(key) = self.quiet_above(id).map(str::to_owned) else {
            self.judges(id, now);
            return;
        };
        if self.quiet[&key].probe != Some(id) {
            return;
        }
        // The folder may hold dead ones beside others that answer, so the next one is asked at once.
        let next = self.next_below(&key);
        let next = next.filter(|next| !self.misses.contains_key(next));
        let quiet = self.quiet.get_mut(&key).expect("it is quiet");
        quiet.is_away = true;
        quiet.probe = next;
        quiet.is_asked = false;
        quiet.again = after(now, AGAIN);
        self.settle_below(&key);
    }

    /// Takes the nearest folder above a place that missed as quiet below which [`MISSES`] places gave no answer, where
    /// none below it gave one since. Its misses count for the folders above it too, so the next one beside it widens it.
    fn judges(&mut self, id: u64, now: Timestamp) {
        for at in &self.places[&id].above {
            let below = (self.misses.iter()).filter(|(id, _)| self.places[id].is_below(at.key()));
            let mut numbers: Vec<u64> = below.map(|(_, number)| *number).collect();
            if numbers.len() < MISSES {
                continue;
            }
            numbers.sort_unstable();
            let since = numbers[numbers.len() - MISSES];
            let answered = |place: &Place| place.answered.is_some_and(|number| number > since);
            // An answer below it is one below all that are above it.
            if !(self.places.values()).any(|place| answered(place) && place.is_below(at.key())) {
                self.is_quiet(at.clone(), now);
            }
            return;
        }
    }

    fn is_quiet(&mut self, at: Spelling, now: Timestamp) {
        let key = at.key().to_owned();
        let below: BTreeSet<u64> = self.below(&key).into_iter().collect();
        for line in &mut self.lines {
            line.retain(|id| !below.contains(id));
        }
        for id in &below {
            self.of_mut(*id).is_in_line = false;
        }
        // Since the last of them went, as one may have been dead for long before.
        let silent = below.iter().filter_map(|id| self.places[id].silent);
        let since = silent.max().unwrap_or(now);
        self.quiet.retain(|_, other| !other.at.is_within(&at));
        let probe = self.probe(&key);
        let quiet = Quiet {
            at,
            since,
            again: after(now, AGAIN),
            probe,
            is_asked: false,
            is_away: false,
        };
        self.quiet.insert(key, quiet);
        for id in below {
            self.settles(id);
        }
    }

    fn below(&self, key: &str) -> Vec<u64> {
        let below = self.places.iter().filter(|(_, place)| place.is_below(key));
        below.map(|(id, _)| *id).collect()
    }

    /// Whether one more place below a quiet folder may be asked at once, by how many of them are out.
    fn may_ask_below(&self, key: &str) -> bool {
        let is_out = |place: &&Place| place.under_way.is_some() && place.is_below(key);
        let out = self.places.values().filter(is_out).count();
        let is_roomy = self.late < LATE / 2;
        out < if is_roomy { 2 * MISSES } else { MISSES }
    }

    /// The place that is asked next below a quiet folder. Where too many are out there already, it is one that nobody read
    /// yet, as long as there is room: it may answer, and those that are out may never come back.
    fn next_below(&self, key: &str) -> Option<u64> {
        if self.may_ask_below(key) {
            self.probe(key)
        } else if self.late < LATE / 2 {
            self.newest_below(key)
        } else {
            None
        }
    }

    /// The place below a quiet folder that came last of those that nobody read yet.
    fn newest_below(&self, key: &str) -> Option<u64> {
        let is_free = |place: &Place| place.is_new() && place.under_way.is_none();
        let mut below = self.places.iter().rev();
        let newest = below.find(|(_, place)| is_free(place) && place.is_below(key));
        newest.map(|(id, _)| *id)
    }

    /// The place that is asked for a quiet folder: the one that answered last of those that did not miss, or else the
    /// one that missed the longest ago, so that each has its turn.
    fn probe(&self, key: &str) -> Option<u64> {
        let free = (self.places.iter())
            .filter(|(_, place)| place.under_way.is_none() && place.is_below(key));
        let best = free.max_by_key(|(id, place)| match self.misses.get(id) {
            None => (true, place.answered.unwrap_or(0)),
            Some(missed) => (false, u64::MAX - missed),
        });
        best.map(|(id, _)| *id)
    }

    /// Takes a place out of those that the pass waits for, where nothing of it comes soon.
    fn settles(&mut self, id: u64) {
        if self.places[&id].is_awaited && !self.may_come(id) {
            self.of_mut(id).is_awaited = false;
            self.awaited -= 1;
        }
    }

    fn settle_below(&mut self, key: &str) {
        for id in self.below(key) {
            self.settles(id);
        }
    }

    /// Takes what the reading `number` of a place brought, and says whether that is news to somebody.
    pub(super) fn ended(&mut self, id: u64, number: u64, read: Read, now: Timestamp) -> bool {
        self.turns += 1;
        if !self.places.contains_key(&id) {
            // It was given up, and then nobody asked for the place any more.
            self.late -= 1;
            self.given_up -= 1;
            self.leaves_the_lanes();
            return false;
        }
        let Read {
            brought,
            answers,
            lies,
        } = read;
        self.count += 1;
        let count = self.count;
        let place = self.of_mut(id);
        let own = place.under_way.take_if(|reading| reading.number == number);
        if own.is_some() && answers {
            self.lies(id, lies);
        }
        let mut is_news = answers && self.of_mut(id).looked.take().is_some();
        for one in brought {
            if one.outcome.is_ok() {
                is_news |= self.of_mut(id).missed.remove(&one.question).is_some();
            }
            self.last.takes(id, one);
        }
        let within = self.within;
        let place = self.of_mut(id);
        let whole = own.as_ref().and_then(|own| own.whole);
        place.whole = place.whole.max(whole.unwrap_or(0));
        if let Some(own) = &own {
            // Nobody may have waited for it, and then nobody saw that it took too long.
            place.was_late = own.is_late || between(own.began, now) >= within;
            place.is_prompt = answers && !place.was_late;
        }
        place.heard = count;
        // One that was given up says nothing of the one that is out since.
        let is_out = place
            .under_way
            .as_ref()
            .is_some_and(|reading| reading.is_late);
        place.unheard = is_out.then_some(count);
        if answers {
            place.silent = None;
            place.again = None;
            place.answered = Some(count);
        } else if own.is_some() {
            place.silent.get_or_insert(now);
            place.again = Some(after(now, AGAIN));
        }
        match own.as_ref().map(|own| (own.lane, own.is_late)) {
            Some((Some(line), is_late)) => {
                self.lanes[line] -= 1;
                self.stuck[line] -= usize::from(is_late);
            }
            Some((None, _)) => self.late -= 1,
            None => {
                self.late -= 1;
                self.given_up -= 1;
            }
        }
        self.leaves_the_lanes();
        if answers {
            self.misses.remove(&id);
            self.speaks(id, now);
        } else if own.is_some() {
            self.is_a_miss(id, number, now);
        }
        self.lines_up(id, now);
        self.settles(id);
        is_news
    }

    /// Takes where a place lies, as its spelling may lead through a link to another drive.
    fn lies(&mut self, id: u64, lies: Lies) {
        let place = self.of_mut(id);
        let was_led = std::mem::replace(&mut place.is_led, lies.is_led);
        let own = place.own.clone();
        let real = match lies.at {
            Some(real) => self.spelt(real.as_deref().and_then(Path::to_str)),
            // No link leads there any more.
            None if was_led => own.spelt().cloned(),
            None => return,
        };
        let known = self.places[&id].above.first();
        if real.as_ref().map(Spelling::key) != known.map(Spelling::key) {
            self.behind.retain(|_, (link, _)| *link != id);
        }
        let Some(real) = real else {
            return;
        };
        let above = real.ancestors();
        if own.spelt().is_none_or(|own| own.key() != real.key()) {
            for one in &above {
                let behind = self.behind.entry(one.key().to_owned());
                behind.or_insert_with(|| (id, own.clone()));
            }
        }
        self.is_at(id, above);
    }

    /// Takes where a link leads by its text, of a place that never gave an answer: where that is dead, those beside the link
    /// are not. Says whether it may be asked for still, as any other there.
    pub(super) fn leads(&mut self, id: u64, to: &Path) -> bool {
        let is_unread = |place: &Place| place.answered.is_none();
        if let Some(to) = self.spelt(to.to_str())
            && self.places.get(&id).is_some_and(is_unread)
        {
            self.of_mut(id).is_led = true;
            self.is_at(id, to.ancestors());
            return self
                .quiet_above(id)
                .is_none_or(|key| self.may_ask_below(key));
        }
        true
    }

    /// Takes that a place lies at the first of `above`. Where it was asked for a quiet folder below which it is not, the
    /// next one is.
    fn is_at(&mut self, id: u64, above: Vec<Spelling>) {
        self.of_mut(id).above = above;
        let quiet = self.quiet.iter();
        let left =
            quiet.filter(|(key, quiet)| quiet.probe == Some(id) && !self.places[&id].is_below(key));
        let left: Vec<String> = left.map(|(key, _)| key.clone()).collect();
        for key in left {
            let next = self.next_below(&key);
            if let Some(quiet) = self.quiet.get_mut(&key) {
                quiet.probe = next;
                quiet.is_asked = false;
            }
        }
    }

    fn spelt(&self, text: Option<&str>) -> Option<Spelling> {
        let folder = Folder::new(text?).ok()?;
        Some(Spelling::of(self.system, &folder))
    }

    /// Takes that a place answered: no folder above it is quiet any more. One below that may be.
    fn speaks(&mut self, id: u64, now: Timestamp) {
        while let Some(key) = self.quiet_above(id).map(str::to_owned) {
            self.quiet.remove(&key);
            let below = self.below(&key);
            for id in &below {
                if self.misses.contains_key(id) && self.quiet_above(*id).is_none() {
                    self.judges(*id, now);
                }
            }
            for id in below {
                self.lines_up(id, now);
                self.settles(id);
            }
        }
    }

    /// Takes that each reading that is out for too long is late, also where nobody waited for it. Where the clock was set
    /// back since, it is out from now on.
    pub(super) fn is_overdue(&mut self, now: Timestamp) {
        for place in self.places.values_mut() {
            if let Some(reading) = &mut place.under_way {
                reading.began = reading.began.min(now);
            }
        }
        let within = self.within;
        self.are_late(now, |reading| between(reading.began, now) >= within);
    }

    fn are_late(&mut self, now: Timestamp, is: impl Fn(&UnderWay) -> bool) {
        let is_late = |(id, place): (&u64, &Place)| {
            let reading = place.under_way.as_ref()?;
            (!reading.is_late && is(reading)).then_some(*id)
        };
        let late: Vec<u64> = self.places.iter().filter_map(is_late).collect();
        for id in late {
            self.is_late(id, now);
        }
    }

    /// Begins a wait, and gives its number.
    pub(super) fn wait_begins(&mut self) -> u64 {
        self.waits += 1;
        self.waits
    }

    /// Whether the pass waits on.
    pub(super) fn awaits_any(&self) -> bool {
        self.awaited > 0
    }

    /// Takes that the wait `wait` took its whole time: whatever was under way at its begin is late, also where the clock
    /// was set back meanwhile.
    pub(super) fn wait_is_over(&mut self, wait: u64, now: Timestamp) {
        self.are_late(now, |reading| reading.waits < wait);
    }

    /// Takes that no pass waits any more.
    pub(super) fn awaits_none(&mut self) {
        for place in self.places.values_mut() {
            place.is_awaited = false;
        }
        self.awaited = 0;
    }

    /// Begins a pass, which has brought ahead what it is likely to ask ([`Lasts::is_wanted`]), and gives its number.
    pub(super) fn pass_begins(&mut self, now: Timestamp) -> u64 {
        self.last.pass += 1;
        self.gives_up(now);
        self.asks_the_quiet(now);
        if self.last.pass.is_multiple_of(FORGOTTEN_AFTER) {
            self.forgets();
        }
        let wanted = self.last.is_wanted();
        let wanted = wanted.filter(|(place, _)| self.may_be_asked(*place, now));
        let wanted: Vec<(u64, Question)> = wanted
            .map(|(place, question)| (place, question.clone()))
            .collect();
        let pass = self.last.pass;
        for place in self.places.values_mut() {
            // Whoever waits longer asks in each pass.
            place
                .missed
                .retain(|_, told| *told + FORGOTTEN_AFTER > pass);
            place.wants.questions.extend(place.missed.keys().cloned());
            place.looked = place.looked.filter(|told| *told + FORGOTTEN_AFTER > pass);
            if place.looked.is_some() && place.wants.whole.is_none() {
                self.count += 1;
                place.wants.whole = Some(self.count);
            }
        }
        let mut awaited = BTreeSet::new();
        for (id, question) in wanted {
            self.of_mut(id).wants.questions.insert(question);
            awaited.insert(id);
        }
        let ids: Vec<u64> = self.places.keys().copied().collect();
        for id in ids {
            self.lines_up(id, now);
        }
        for id in awaited {
            if self.may_come(id) && !self.places[&id].is_awaited {
                self.of_mut(id).is_awaited = true;
                self.awaited += 1;
            }
        }
        self.last.pass
    }

    /// Has one place asked of each quiet folder for which it is time.
    fn asks_the_quiet(&mut self, now: Timestamp) {
        let is_due = |quiet: &Quiet| quiet.probe.is_none() && is_time(quiet.again, now);
        let due = self.quiet.iter().filter(|(_, quiet)| is_due(quiet));
        let due: Vec<String> = due.map(|(key, _)| key.clone()).collect();
        for key in due {
            let probe = self.next_below(&key);
            if let Some(quiet) = self.quiet.get_mut(&key) {
                quiet.probe = probe;
                quiet.is_asked = false;
            }
        }
    }

    /// Gives up the readings that never came back ([`GIVEN_UP`]).
    fn gives_up(&mut self, now: Timestamp) {
        for place in self.places.values_mut() {
            let is_out = |reading: &mut UnderWay| {
                // One that has no room beside the lanes keeps its lane.
                let is_beside = reading.is_late && reading.lane.is_none();
                is_beside && between(reading.began, now) >= GIVEN_UP
            };
            if self.given_up < 2 * MISSES && place.under_way.take_if(is_out).is_some() {
                self.given_up += 1;
            }
        }
    }

    /// Forgets the answers and the places that nobody asks for any more.
    fn forgets(&mut self) {
        let is_silent = |id: &u64| self.is_silent(*id);
        let silent: HashSet<u64> = self.places.keys().copied().filter(is_silent).collect();
        self.last.forgets(|place| silent.contains(&place));
        let known: HashSet<u64> = self.last.places().collect();
        let pass = self.last.pass;
        self.places.retain(|id, place| {
            let is_busy = place.under_way.is_some() || place.is_in_line || place.is_awaited;
            is_busy || known.contains(id) || place.touched + FORGOTTEN_AFTER > pass
        });
        let places = &self.places;
        self.keys.retain(|_, id| places.contains_key(id));
        self.behind.retain(|_, (link, _)| places.contains_key(link));
        self.misses.retain(|id, _| places.contains_key(id));
        self.quiet
            .retain(|key, _| places.values().any(|place| place.is_below(key)));
        for quiet in self.quiet.values_mut() {
            quiet.probe = quiet.probe.filter(|id| places.contains_key(id));
        }
    }

    /// The folders that give no answer.
    pub(super) fn silent(&self) -> Vec<Silent> {
        let quiet = self.quiet.values().map(|quiet| Silent {
            at: PathBuf::from(quiet.at.text()),
            since: quiet.since,
            is_all_below: true,
        });
        let places = self.places.iter().filter_map(|(id, place)| {
            let since = place.silent?;
            self.quiet_above(*id).is_none().then(|| Silent {
                at: place.own.folder().to_owned(),
                since,
                is_all_below: false,
            })
        });
        quiet.chain(places).collect()
    }

    /// How many answers are kept, and of how many places.
    #[cfg(test)]
    pub(super) fn kept(&self) -> (usize, usize) {
        (self.last.len(), self.places.len())
    }

    /// How many readings were given up and are out still.
    #[cfg(test)]
    pub(super) fn given_up(&self) -> usize {
        self.given_up
    }

    /// How many readings are out, but for those that were given up.
    #[cfg(test)]
    pub(super) fn out(&self) -> usize {
        let places = self.places.values();
        places.filter(|place| place.under_way.is_some()).count()
    }

    /// How many readings are out that are not late.
    #[cfg(test)]
    pub(super) fn in_time(&self) -> usize {
        let under_way = self
            .places
            .values()
            .filter_map(|place| place.under_way.as_ref());
        under_way.filter(|reading| !reading.is_late).count()
    }

    /// Whether the folder of a place is read now.
    #[cfg(test)]
    pub(super) fn is_out(&self, folder: &Path) -> bool {
        let mut places = self.places.values();
        places.any(|place| place.own.folder() == folder && place.under_way.is_some())
    }

    /// The places that are read now, each with its folder.
    #[cfg(test)]
    pub(super) fn under_way(&self) -> Vec<(u64, PathBuf)> {
        let read = (self.places.iter()).filter(|(_, place)| place.under_way.is_some());
        read.map(|(id, place)| (*id, place.own.folder().to_owned()))
            .collect()
    }

    /// Holds the counts against the places that they are of.
    #[cfg(test)]
    pub(super) fn is_sound(&self) {
        let of = |is: &dyn Fn(&Place) -> bool| self.places.values().filter(|one| is(one)).count();
        let lane = |one: &Place| one.under_way.as_ref().map(|one| one.lane);
        for line in 0..2 {
            assert_eq!(self.lanes[line], of(&|one| lane(one) == Some(Some(line))));
            assert!(self.lanes[line] <= LANES, "a lane too many");
            let is_stuck = |one: &UnderWay| one.is_late && one.lane == Some(line);
            let stuck = of(&|one| one.under_way.as_ref().is_some_and(is_stuck));
            assert_eq!(self.stuck[line], stuck);
            assert!(stuck == 0 || self.late == LATE, "there is room");
            let in_line = of(&|one| one.is_in_line && one.line() == line);
            assert_eq!(self.lines[line].len(), in_line);
        }
        assert_eq!(
            self.late,
            of(&|one| lane(one) == Some(None)) + self.given_up
        );
        assert!(self.late <= LATE, "{} are late", self.late);
        assert_eq!(self.awaited, of(&|one| one.is_awaited));
        for id in self.misses.keys() {
            assert!(self.places[id].silent.is_some(), "it missed and answered");
        }
    }
}
