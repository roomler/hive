use hive_core::placement::Tier;
use hive_core::spine::{Generation, RotationCause};
use hive_rules::sanitizer::{Hit, Why};

use super::*;
use crate::handoff::format::{From, Section, Stands};

/// An invented value.
const VALUE: &str = "planted0value0one";

fn handle() -> SecretRef {
    SecretRef::Handle {
        handle: "vault:acme/reports-db"
            .to_owned()
            .try_into()
            .unwrap_or_else(|error| panic!("{error}")),
    }
}

/// A finder of the one value, as the matcher of the vault is one of many.
struct Planted;

impl Finder for Planted {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        text.windows(VALUE.len())
            .enumerate()
            .filter(|(_, window)| *window == VALUE.as_bytes())
            .map(|(start, _)| Hit {
                start,
                end: start + VALUE.len(),
                secret: handle(),
            })
            .collect()
    }

    fn longest(&self) -> usize {
        VALUE.len()
    }
}

fn front(agent: &str) -> Front {
    Front {
        agent: agent.to_owned(),
        run: "ep-26".to_owned(),
        generation: Generation::FIRST,
        from: From {
            harness: "claude-code".parse().expect("a harness"),
            tier: Some(Tier::Fast),
            account: None,
            node: None,
        },
        cause: RotationCause::Cache,
    }
}

#[test]
fn a_document_without_a_value_stands_as_it_was_written() {
    let mut sections = Sections::default();
    sections.set(Section::Goal, "Read the report.");
    let front = front("ep-26/finish-1");
    for (how, title) in [
        (CarryHow::Handoff, Title::Handoff),
        (CarryHow::Pack, Title::Pack),
    ] {
        let carried =
            Carried::of(how, &front, Stands::Open, &sections, &Planted).expect("nothing is held");
        assert_eq!(carried.how(), how);
        assert_eq!(
            carried.text(),
            write(title, &front, Stands::Open, &sections)
        );
        assert_eq!(carried.masked(), []);
    }
}

/// A value is masked wherever it stands, the front matter included, and its secret is named once.
#[test]
fn a_value_never_stands_in_what_is_stored_or_sent() {
    let mut sections = Sections::default();
    for section in Section::ALL {
        sections.set(section, &format!("The database takes {VALUE} as its word."));
    }
    let carried = Carried::of(
        CarryHow::Handoff,
        &front(VALUE),
        Stands::Open,
        &sections,
        &Planted,
    )
    .expect("nothing is held");
    assert!(!carried.text().contains(VALUE), "{}", carried.text());
    assert_eq!(
        carried.text().matches("vault:acme/reports-db").count(),
        Section::ALL.len() + 1
    );
    assert_eq!(carried.masked(), [handle()]);
    let read = Sections::read(carried.text());
    assert_eq!(read.missing(), [], "the document is still one");
}

/// Escapes in more layers than the sanitizer takes out: the document is held whole.
#[test]
fn a_document_that_cannot_be_read_to_its_end_is_held() {
    let mut deep = format!("\"{VALUE}\"");
    for _ in 0..20 {
        deep = serde_json::Value::from(deep).to_string();
        if deep.len() > 4_000_000 {
            break;
        }
    }
    let mut sections = Sections::default();
    sections.set(Section::Goal, &deep);
    let held = Carried::of(
        CarryHow::Pack,
        &front("ep-26/finish-1"),
        Stands::Open,
        &sections,
        &Planted,
    )
    .expect_err("the text is held");
    assert!(matches!(held.why(), Why::Layers | Why::Stays));
}

/// A section that the agent left out comes from a pack, whose parts have their bounds: it is cut no further, so
/// that a long prompt which is not finished stands in the handoff as whole as in the pack.
#[test]
fn a_section_from_a_pack_keeps_the_bound_of_the_pack() {
    let long = format!(
        "{}{VALUE} NEVER publish before Friday.",
        "word ".repeat(2_000)
    );
    let mut own = Sections::default();
    own.set(Section::Goal, &long);
    let mut pack = Sections::default();
    pack.set(Section::Goal, "Another goal.");
    pack.set(Section::Next, &long);
    let front = front("ep-26/finish-1");
    let filled = own.filled_from(&pack);
    let carried = Carried::of(CarryHow::Handoff, &front, Stands::Open, &filled, &Planted)
        .expect("nothing is held");
    let read = Sections::read(carried.text());
    let goal = read.get(Section::Goal).expect("a goal");
    assert!(goal.len() <= SECTION && goal.ends_with(" bytes cut]"));
    let next = read.get(Section::Next).expect("the prompts");
    assert!(next.ends_with("NEVER publish before Friday."), "{next}");
    assert!(!carried.text().contains(VALUE));
    // What takes its place is the agent's again.
    let mut again = filled;
    again.set(Section::Next, &long);
    let carried = Carried::of(CarryHow::Handoff, &front, Stands::Open, &again, &Planted)
        .expect("nothing is held");
    assert!(!carried.text().contains("Friday"));
}

/// What an agent wrote is cut section by section where it is too long, and never within a value: the
/// value is masked first. A pack comes with its parts cut, and is cut no further.
#[test]
fn a_section_of_a_handoff_has_a_bound() {
    for before in [
        SECTION - 60,
        SECTION - 34 - VALUE.len() / 2,
        SECTION - 8,
        SECTION,
    ] {
        let mut sections = Sections::default();
        sections.set(
            Section::Goal,
            &format!("{}{VALUE} {}", "x".repeat(before), "word ".repeat(200_000)),
        );
        sections.set(Section::Next, "Go on.");
        let front = front("ep-26/finish-1");
        let carried = Carried::of(CarryHow::Handoff, &front, Stands::Open, &sections, &Planted)
            .expect("nothing is held");
        assert!(!carried.text().contains("planted"), "{before}");
        assert_eq!(carried.masked(), [handle()], "{before}");
        let read = Sections::read(carried.text());
        let goal = read.get(Section::Goal).expect("a goal");
        assert!(goal.len() <= SECTION && goal.ends_with(" bytes cut]"));
        assert_eq!(read.get(Section::Next), Some("Go on."));
        let pack = Carried::of(CarryHow::Pack, &front, Stands::Open, &sections, &Planted)
            .expect("nothing is held");
        assert!(pack.text().len() > 1_000_000);
    }
}
