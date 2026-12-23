//! A client that keeps the rules of the contract, over a file that changes at drawn times: what it
//! holds at the end is what one that comes then reads, and it never holds a line that another
//! account may have written. The draws come from fixed seeds, so a run that fails fails again.

use hive_core::clock::{Entropy as _, SeededEntropy};

use super::*;

/// The plays of each kind.
const PLAYS: u64 = 1_500;

/// Numbers drawn from a seed.
struct Drawn(SeededEntropy);

impl Drawn {
    /// A number below `n`, which is under 65,536.
    fn below(&self, n: usize) -> usize {
        let bytes = self.0.draw().expect("a seeded source draws");
        usize::from(u16::from_le_bytes([bytes[0], bytes[1]])) % n
    }
}

/// An item as the client holds it: its place in the file, by its id, and its words.
type Held = ((u64, u64), String);

fn held(item: &TranscriptItem) -> Held {
    let (line, at) = item.id.as_str().split_once('-').expect("two numbers");
    let number = |text: &str| text.parse().expect("a number");
    ((number(line), number(at)), said(item))
}

/// The offset that a cursor names.
fn offset(cursor: &TranscriptCursor) -> u64 {
    let (at, _) = cursor.as_str().split_once('.').expect("an offset");
    at.parse().expect("a number")
}

/// The page that a client is given, where it is given one.
fn asked(file: &OneFile, before: Option<&TranscriptCursor>, limit: usize) -> Option<Page> {
    let look = file.opened().ok()?;
    page(&look, reads(&Masks::none(), &SMALL), before, limit).ok()?
}

/// What a client holds.
#[derive(Default)]
struct Client {
    /// Whether it loaded a page since the last reset.
    paged: bool,
    pages: Vec<Held>,
    stream: Vec<Held>,
    older: Option<TranscriptCursor>,
    /// Where its stream stands.
    last: Option<TranscriptCursor>,
    /// Where the last page ended that it loaded.
    read_to: u64,
}

impl Client {
    fn has(&self, id: (u64, u64)) -> bool {
        self.pages
            .iter()
            .chain(&self.stream)
            .any(|(held, _)| *held == id)
    }

    /// Loads the newest page.
    fn load(&mut self, file: &OneFile, limit: usize) {
        let Some(page) = asked(file, None, limit) else {
            return;
        };
        self.pages.clear();
        let items: Vec<Held> = page.items.iter().map(held).collect();
        self.pages = items.into_iter().filter(|(id, _)| !self.has(*id)).collect();
        self.older = page.older;
        self.paged = true;
        self.read_to = offset(&page.newer);
        self.last.get_or_insert(page.newer);
    }

    /// Loads the page before those that it holds: whether there was one.
    fn load_older(&mut self, file: &OneFile, limit: usize) -> bool {
        let Some(page) = self
            .older
            .clone()
            .and_then(|before| asked(file, Some(&before), limit))
        else {
            return false;
        };
        let mut pages: Vec<Held> = page.items.iter().map(held).collect();
        pages.retain(|(id, _)| !self.has(*id));
        pages.append(&mut self.pages);
        self.pages = pages;
        self.older = page.older;
        true
    }

    fn take(&mut self, frame: TranscriptFrame, file: &OneFile, limit: usize) {
        match frame {
            TranscriptFrame::Reset(reset) => {
                *self = Self {
                    last: Some(reset.cursor),
                    ..Self::default()
                };
                self.load(file, limit);
            }
            TranscriptFrame::Appended(appended) => {
                for item in &appended.items {
                    let (id, words) = held(item);
                    assert!(!self.stream.iter().any(|(held, _)| *held == id), "twice");
                    let page = self.pages.iter_mut().find(|(held, _)| *held == id);
                    if let Some(page) = page {
                        page.1 = words;
                    } else {
                        self.stream.push((id, words));
                    }
                }
                self.last = Some(appended.cursor);
            }
            TranscriptFrame::CaughtUp(caught_up) => {
                self.last = Some(caught_up.cursor);
                if !self.paged {
                    self.load(file, limit);
                }
            }
            _ => {}
        }
    }

    /// All that it holds, in the order of the file.
    fn all(&self) -> Vec<Held> {
        let mut all: Vec<Held> = self.pages.iter().chain(&self.stream).cloned().collect();
        all.sort();
        all
    }
}

/// One play of the seed `seed`: with `refusals`, another account may write the file at times.
fn play(seed: u64, refusals: bool) {
    let drawn = Drawn(SeededEntropy::new(seed));
    let bounds = Bounds {
        kept: [1, 200, 1_500][drawn.below(3)],
        ..SMALL
    };
    let limit = 1 + drawn.below(6);
    let file = OneFile::of("");
    let length = || file.with(|file| file.bytes.len());
    let mut written = 0;
    let mut line = |planted: bool| {
        written += 1;
        let long = "y".repeat(if drawn.below(12) == 0 {
            drawn.below(400)
        } else {
            0
        });
        if planted {
            words(&format!("planted {written}{long}"))
        } else if drawn.below(6) == 0 {
            format!("{{\"p\":{written}}}\n")
        } else {
            words(&format!("line {written}{long}"))
        }
    };
    let mut tails = open(&file, bounds);
    let mut client = Client::default();
    client.load(&file, limit);
    let mut viewer = view(&tails, client.last.clone());
    // The rest of a line that was written in part.
    let mut rest = String::new();
    let mut refused = false;
    for step in 0..20 + drawn.below(60) {
        match drawn.below(20) {
            0..=6 => {
                let text = std::mem::take(&mut rest) + &line(refused);
                let part = if drawn.below(3) == 0 {
                    drawn.below(text.len())
                } else {
                    text.len()
                };
                file.append(&text[..part]);
                rest = text[part..].to_owned();
            }
            // It is cut at any byte, or written anew whole.
            what @ (7 | 8) => {
                let at = if what == 7 {
                    drawn.below(length() + 1)
                } else {
                    0
                };
                // The page of the sessions names this one: a page that was loaded at a reset may be
                // ahead of the stream, which is then told of no cut between the two, nor of one that takes
                // the end of the line before its place, where that end is written again.
                let place = client.last.as_ref().map_or(0, offset);
                let cut = u64::try_from(at).expect("an offset");
                if cut + 1 >= place && cut < client.read_to {
                    continue;
                }
                rest.clear();
                let moved = !refused && drawn.below(2) == 0;
                let anew = if what == 7 {
                    String::new()
                } else {
                    line(refused) + &line(refused)
                };
                file.with(|file| {
                    file.bytes.truncate(at);
                    file.bytes.extend_from_slice(anew.as_bytes());
                    file.written += 1;
                    // The importer moves the place with a file that it finds cut.
                    if moved {
                        let end = u64::try_from(file.bytes.len()).expect("a length");
                        file.from = file.from.min(end);
                    }
                });
            }
            9 if refusals => {
                refused = !refused;
                file.with(|file| {
                    if refused {
                        file.shut = Some(UnreadWhy::Refused);
                    } else {
                        // What the other account did not begin is not written any more.
                        let begun = file.bytes.last().is_some_and(|last| *last != b'\n');
                        let end = rest.find('\n').map_or(0, |end| end + 1);
                        rest.truncate(if begun { end } else { 0 });
                        file.shut = None;
                        file.from = u64::try_from(file.bytes.len()).expect("a length");
                    }
                });
            }
            10 if !refused => {
                let why = [UnreadWhy::Gone, UnreadWhy::Locked, UnreadWhy::NotLooked][step % 3];
                file.with(|file| file.shut = Some(why));
                viewer.look();
                file.with(|file| file.shut = None);
            }
            11 => {
                drop(viewer);
                if drawn.below(2) == 0 {
                    tails = open(&file, bounds);
                }
                viewer = view(&tails, client.last.clone());
            }
            12 | 13 => {
                client.load_older(&file, limit);
            }
            _ => viewer.look(),
        }
        for _ in 0..drawn.below(4) {
            let Next::Frame(text) = viewer.gives() else {
                break;
            };
            let frame = TranscriptFrame::read(&text).expect("the frame reads");
            client.take(frame.expect("a frame of this build"), &file, limit);
        }
        let planted = client
            .all()
            .iter()
            .any(|(_, text)| text.contains("planted"));
        assert!(!planted, "seed {seed}, step {step}: a planted line is held");
    }
    // It comes to rest, and the client reads all that it lacks.
    if refused {
        file.append(&rest);
        file.append("\n");
        let from = u64::try_from(length()).expect("a length");
        file.with(|file| (file.from, file.shut) = (from, None));
    }
    // A client keeps what it holds while nothing can be read, as here where the line that lies over
    // the place has no end.
    if asked(&file, None, limit).is_none() {
        file.append("\n");
    }
    for _ in 0..5 * HEAD_LOOKS {
        viewer.look();
        for frame in every_frame(&mut viewer) {
            client.take(frame, &file, limit);
        }
    }
    let mut fresh = Client::default();
    for client in [&mut client, &mut fresh] {
        if !client.paged {
            client.load(&file, limit);
        }
        while client.load_older(&file, limit) {}
    }
    // What was read before a refusal may stay with a client: the page alone holds it back.
    let from = file.with(|file| file.from);
    let mut holds = client.all();
    holds.retain(|((line, _), _)| *line >= from);
    assert_eq!(holds, fresh.all(), "seed {seed}, from {from}");
}

#[test]
fn a_client_that_keeps_the_rules_holds_what_a_new_one_reads() {
    for seed in 1..=PLAYS {
        play(seed, false);
    }
}

#[test]
fn a_client_holds_no_line_that_another_account_may_have_written() {
    for seed in 1..=PLAYS {
        play(seed, true);
    }
}
