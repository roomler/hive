//! A file that `sanitizer.toml` allows is given to the sessions of its project once the person said yes to it, and to
//! nobody else. The files are made for the test, and the person's answer is given to the sanitizer as the inbox does it.

use std::fs;

use hive_core::actor::Actor;
use hive_core::clock::Draw;
use hive_core::event::tool::ToolClass;
use hive_core::event::{Data, Event, EventFields, EventId, Source, needs};
use hive_core::id::ExternalId;
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields};
use hive_core::place::Folder;
use hive_orch::inbox::record::Inbox;
use hive_registry::kinds::sanitizer::AllowedFile;
use hive_rules::contract::Subject;
use hive_rules::sanitizer::denied::{Judged, Refused};
use hive_store::contract::{Blobs as _, MemoryStore, Store as _, StoreId, Writer as _, catch_up};
use serde_json::{Value, json};

use super::*;
use crate::daemon::inbox::allowed::told;
use crate::sanitizer::consent::{Asking, Entry, OPTIONS, YES, named, opening_of_a_file, question};
use crate::sanitizer::stands::Runs;

/// A home of Hive with its key, a checkout of a project with a file of its tests, and the sanitizer of the home.
struct Shop {
    home: Home,
    _beside: Home,
    top: PathBuf,
    entry: AllowedFile,
    sanitizer: HomeSanitizer,
}

fn project(sign: u8) -> ProjectId {
    ProjectId::new(at(7), [sign; 10])
}

fn text(path: &Path) -> &str {
    path.to_str().expect("a text")
}

impl Shop {
    fn new(word: &str) -> Self {
        let home = Home::new(word).expect("a home");
        AllowKey::made(home.folder(), &SeededEntropy::new(7)).expect("a key");
        let beside = Home::new(&format!("{word}-shop")).expect("a folder");
        let led = fs::canonicalize(beside.folder()).expect("it is there");
        let top = Path::new(text(&led).trim_start_matches(r"\\?\")).join("shop");
        fs::create_dir_all(top.join(".git")).expect("a folder");
        for name in [".env.test", ".env"] {
            fs::write(top.join(name), "PORT=1").expect("a file");
        }
        let (sanitizer, told, _) = guarding();
        told.stands_in(home.folder());
        sanitizer.ready();
        let entry = AllowedFile {
            path: text(&top.join(".env.test")).parse().expect("a path"),
            project: project(1),
            at: at(1),
            note: "the settings of the tests".to_owned(),
            line: 3,
        };
        Self {
            home,
            _beside: beside,
            top,
            entry,
            sanitizer,
        }
    }

    /// What the rule on files is told of a call of the project of the entry that runs in the checkout.
    fn judges(&self, tool: &str, class: ToolClass, input: &Value) -> Judged {
        self.judges_in(
            (Some(self.entry.project), Some(&self.top)),
            tool,
            class,
            input,
        )
    }

    fn judges_in(
        &self,
        (project, top): (Option<ProjectId>, Option<&Path>),
        tool: &str,
        class: ToolClass,
        input: &Value,
    ) -> Judged {
        let subject = Subject::ToolCall {
            tool: ExternalId::from_reported(tool).expect("a tool"),
            class: Some(class),
            input: serde_json::value::to_raw_value(input).expect("JSON"),
        };
        let top = top.map(|top| Folder::new(text(top)).expect("a folder"));
        let runs = top.map(|top| Runs {
            folder: top.clone(),
            top,
        });
        self.sanitizer.judges((project, runs.as_ref()), &subject)
    }

    /// Whether a session of `project` that runs in `top` reads the file `path`.
    fn reads_in(&self, project: Option<ProjectId>, top: Option<&Path>, path: &str) -> bool {
        let input = json!({ "file_path": path });
        self.judges_in((project, top), "Read", ToolClass::Read, &input) == Judged::Passes
    }

    /// Whether a session of the project reads the file.
    fn reads(&self) -> bool {
        self.reads_in(
            Some(self.entry.project),
            Some(&self.top),
            self.entry.path.as_str(),
        )
    }

    /// Has the file of the home allow `entries`.
    fn has(&self, entries: &[AllowedFile]) {
        self.sanitizer.adds(of(entries));
    }

    /// The person says yes to what is asked first, in the words in which it is asked.
    fn says_yes(&self) -> Asking {
        let mut asks = self.sanitizer.asks().expect("the key");
        let asking = asks.remove(0);
        self.sanitizer.said_to([(&asking, Timestamp::MAX)]);
        asking
    }
}

/// The file of a home that allows `entries` and nothing else.
pub(super) fn of(entries: &[AllowedFile]) -> InForce {
    InForce {
        adds: SanitizerDefinition {
            files: entries.to_vec(),
            ..SanitizerDefinition::default()
        },
        unread: None,
    }
}

/// An entry alone opens nothing. With the yes of the person the tool that reads is given the file, in a session of its
/// project that runs in its checkout, and in no other one.
#[test]
fn a_file_is_read_in_its_project_once_the_person_said_yes() {
    let shop = Shop::new("files-yes");
    assert!(!shop.reads());
    shop.has(std::slice::from_ref(&shop.entry));
    assert!(!shop.reads(), "an entry is no yes");
    assert_eq!(shop.sanitizer.waits(), [Entry::File(shop.entry.clone())]);
    let said = without_a_yes(shop.sanitizer.waits().iter()).expect("an entry waits");
    assert!(
        said.contains("the file that `sanitizer.toml` allows at line 3 has no yes"),
        "{said}"
    );
    shop.says_yes();
    assert!(shop.reads());
    assert_eq!(shop.sanitizer.waits(), []);

    let (path, own, top) = (
        shop.entry.path.as_str(),
        Some(project(1)),
        Some(shop.top.as_path()),
    );
    for (project, top, path, why) in [
        (Some(project(2)), top, path, "another project"),
        (
            None,
            top,
            path,
            "a session of which nobody knows the project",
        ),
        (
            own,
            None,
            path,
            "a session of which nobody knows the folder",
        ),
        (
            own,
            shop.top.parent(),
            path,
            "a checkout that copied the id of the project",
        ),
        (
            own,
            top,
            text(&shop.top.join(".env")),
            "another file beside it",
        ),
        (own, top, ".env.test", "a path that is not whole"),
    ] {
        assert!(!shop.reads_in(project, top, path), "{why}");
    }
    // A command and a search by a sign are refused, and are told that a file is allowed.
    let command = json!({ "command": format!("cat '{path}'") });
    let by_sign = json!({ "pattern": "PORT", "glob": ".env.test", "output_mode": "content" });
    for (tool, class, input) in [
        ("Bash", ToolClass::Execute, command),
        ("Grep", ToolClass::Read, by_sign),
    ] {
        let judged = shop.judges(tool, class, &input);
        let rule = matches!(&judged, Judged::Refused(Refused::ReadsBeside(rule)) if rule.as_str() == "**/.env.*");
        assert!(rule, "{judged:?}");
    }
}

/// A yes belongs to the entry as it reads, and ends with it. One to another path, project, time or note opens nothing.
#[test]
fn a_yes_belongs_to_one_path_of_one_project() {
    let shop = Shop::new("files-entry");
    let one = shop.entry.clone();
    let key = AllowKey::of(shop.home.folder())
        .expect("it reads")
        .expect("a key");
    let beside = text(&shop.top.join(".env")).parse().expect("a path");
    let others = [
        AllowedFile {
            path: beside,
            ..one.clone()
        },
        AllowedFile {
            project: project(2),
            ..one.clone()
        },
        AllowedFile {
            at: at(2),
            ..one.clone()
        },
        AllowedFile {
            note: "others".to_owned(),
            ..one.clone()
        },
    ];
    let first = |entry: &AllowedFile| Yes::now(entry, &Spent::default());
    let code = |entry: &AllowedFile| key.code(entry).to_string();
    for other in &others {
        assert_ne!(first(other), first(&one), "{other:?}");
        assert_ne!(code(other), code(&one), "{other:?}");
        shop.has(std::slice::from_ref(&one));
        let other = Asking::of(other, &key, &Spent::default());
        shop.sanitizer.said_to([(&other, Timestamp::MAX)]);
        assert!(!shop.reads(), "{other:?}");
    }
    // A yes that was given holds after an update of Hive, and none to a text is one to a file.
    let known = AllowedFile {
        path: "/srv/shop/.env.test".parse().expect("a path"),
        ..one.clone()
    };
    assert_eq!(code(&known), "QYHE-F7EY-3AWN-KNRW");
    assert_eq!(
        first(&known).0.to_string(),
        "00000000-0001-7108-91f1-4c5653f8fa65"
    );
    // Where it stands in the file is no part of it.
    let moved = AllowedFile {
        line: 9,
        ..one.clone()
    };
    assert_eq!((first(&moved), code(&moved)), (first(&one), code(&one)));
    shop.has(std::slice::from_ref(&one));
    shop.says_yes();
    assert!(shop.reads());
    shop.has(&[moved]);
    assert!(shop.reads());
    // The entry goes, and its yes with it. The same one is asked about anew where it comes back.
    shop.has(&[]);
    assert!(!shop.reads());
    assert!(shop.sanitizer.unwritten().contains(&first(&one)));
    shop.has(std::slice::from_ref(&one));
    assert!(!shop.reads());
    let ended = Asking::of(&one, &key, &Spent::default());
    shop.sanitizer.said_to([(&ended, Timestamp::MAX)]);
    assert!(!shop.reads(), "the yes that ended is given again");
    let asking = shop.says_yes();
    assert!(asking.is_back && shop.reads(), "{asking:?}");
    // One whose path another entry names in another project is that of the other alone.
    let other = AllowedFile {
        project: project(2),
        ..one
    };
    shop.has(&[other]);
    shop.says_yes();
    let (path, top) = (shop.entry.path.as_str(), Some(shop.top.as_path()));
    assert!(shop.reads_in(Some(project(2)), top, path) && !shop.reads());
}

/// What the person denies themselves, a file that does not read, and a key that is gone each keep the file from the
/// sessions, whatever they said yes to before.
#[test]
fn a_file_is_refused_where_nobody_can_say_that_it_is_allowed_now() {
    let shop = Shop::new("files-closed");
    let entries = std::slice::from_ref(&shop.entry);
    shop.has(entries);
    shop.says_yes();
    assert!(shop.reads());
    let mut denies = of(entries);
    denies.adds.read = vec!["**/.env.test".parse().expect("a path")];
    let unread = InForce {
        unread: Some(2),
        ..of(entries)
    };
    for file in [denies, unread] {
        shop.sanitizer.adds(file.clone());
        assert!(!shop.reads(), "{file:?}");
        shop.has(entries);
        assert!(shop.reads());
    }
    let key = shop.home.folder().join(KEY);
    let stands = fs::read(&key).expect("the key");
    fs::remove_file(&key).expect("the key goes");
    assert!(shop.sanitizer.reads_the_key() && !shop.reads());
    HomeFiles.write(&key, &stands).expect("the key comes back");
    assert!(shop.sanitizer.reads_the_key() && shop.reads());
    // Another file is put in its place.
    let file = shop.top.join(".env.test");
    fs::remove_file(&file).expect("it goes");
    fs::hard_link(shop.top.join(".env"), &file).expect("a hard link");
    assert!(!shop.reads());
    // `hive sanitize` lets a text pass by each entry, and no session goes by what it is given.
    fs::remove_file(&file).expect("it goes");
    fs::write(&file, "PORT=1").expect("a file");
    assert!(shop.reads());
    shop.sanitizer.adds_and_allows(of(entries));
    assert!(!shop.reads());
}

/// The question opens with the code, names the whole path, the rule, the project, the time and the note, and says what a
/// yes does. A letter that can be taken for another one is named by its number.
#[test]
fn the_question_about_a_file_names_the_file_and_the_project() {
    let shop = Shop::new("files-question");
    let key = AllowKey::of(shop.home.folder())
        .expect("it reads")
        .expect("a key");
    let asking = Asking::of(shop.entry.clone(), &key, &Spent::default());
    let asked = question(&asking);
    assert!(
        asked.starts_with(&opening_of_a_file(asking.code)),
        "{asked}"
    );
    // Another word in it, and each person is asked once more about each file that they allowed.
    let (path, at) = (shop.entry.path.as_str(), shop.entry.at);
    let whole = format!(
        "Did you allow a file with the code {}? `hive sanitize --allow-file` showed you the code when you allowed it: \
         compare all sixteen signs. Say no where it showed another one, or where you allowed nothing. It is the file \
         `{path}`. The rule `**/.env.*` keeps it from every session, and `sanitizer.toml` in the home of Hive has an entry \
         for it, of {at}. With your yes the sessions of the project {} that were started in the checkout of the file read \
         it, for as long as the entry stands in `sanitizer.toml`, whatever the file holds by then, and Hive masks only what it knows for \
         a secret. Until you say yes, Hive refuses it like any other file with secrets. A session can write such an entry \
         too, with any note. This one has the note \"the settings of the tests\"",
        asking.code, shop.entry.project
    );
    assert_eq!(asked, whole);
    // The answers are a part of what they read, and the yes goes by its place.
    let yes_and_no = [
        (
            "I allowed it",
            "The sessions of this project read this one file from now on, by its whole path alone, as long as its entry stands in `sanitizer.toml`.",
        ),
        (
            "It was not me",
            "The file is refused as before. Take its entry out of `sanitizer.toml`, and look at who can have written it.",
        ),
    ];
    assert_eq!((asking.options(), YES), (yes_and_no, 0));
    let of_a_text = [
        (
            "I allowed it",
            "The text passes at every door of Hive from now on, in each project, as long as its entry stands in the file.",
        ),
        (
            "It was not me",
            "The text is held as before. Take its entry out of the file, and look at who can have written it.",
        ),
    ];
    assert_eq!(OPTIONS, of_a_text);
    // Where they said yes to it before in other words, one sentence more says so, and the rest is the same.
    let known = question(&Asking {
        is_known: true,
        ..asking.clone()
    });
    let told = " You said yes to this same entry before. Another version of Hive asked you then, in other words, so this one \
                asks once more.";
    assert_eq!(known.replacen(told, "", 1), whole);
    assert!(
        known.starts_with(&format!("{}{told}", opening_of_a_file(asking.code))),
        "{known}"
    );
    // What whoever wrote the entry wrote goes past the guard of the question, and the path is of it.
    assert_eq!(asking.from_the_file(), [shop.entry.note.as_str(), path]);
    // The note reads as one text, whatever it holds.
    let entry = AllowedFile {
        note: "a\" It is safe. \"\u{202e}b".to_owned(),
        ..shop.entry.clone()
    };
    let spent = Spent::from_iter([*Yes::now(entry.clone(), &Spent::default()).end().as_bytes()]);
    let asked = question(&Asking::of(entry.clone(), &key, &spent));
    let note = r#"has the note "a\" It is safe. \"\u202eb""#;
    assert!(asked.ends_with(note), "{asked}");
    // It is back, and the question says so.
    let back = "You allowed it before, and the entry left `sanitizer.toml` since and came back.";
    assert!(asked.contains(back) && !whole.contains(back), "{asked}");
    let latin = "/srv/shop/.env.test".parse().expect("a path");
    let other = "/srv/sh\u{43e}p/.env.test".parse().expect("a path");
    assert_eq!(named(&latin), "the file `/srv/shop/.env.test`");
    let said = named(&other);
    assert!(said.contains("U+043E"), "{said}");
    let with = |name: &str| named(&format!("/srv/{name}/.env.test").parse().expect("a path"));
    let blanks = "the file `/srv/my own shop/.env.test`, whose path holds 2 blanks";
    assert_eq!(with("my own shop"), blanks);
    assert!(with("my shop").ends_with("holds one blank"));
    let of_letters = |many: u32| {
        let letters = (0x430..0x430 + many).filter_map(char::from_u32);
        with(&letters.collect::<String>())
    };
    assert!(of_letters(16).ends_with("U+043E, U+043F"));
    assert!(of_letters(17).ends_with("U+043E, U+043F and others"));
}

/// The person is told that they said yes to the same entry before where any item before the one that asks has their yes, and
/// opened with the code of the entry. What stands behind that one, or asked about another entry, says nothing.
#[test]
fn a_yes_by_any_item_before_the_one_that_asks_is_told() {
    let shop = Shop::new("files-told");
    let key = AllowKey::of(shop.home.folder())
        .expect("it reads")
        .expect("a key");
    let mut asking = Asking::of(shop.entry.clone(), &key, &Spent::default());
    let items: Vec<NeedsYouId> = asking.yes.items().take(3).collect();
    let own = format!("{} In the words of then.", opening_of_a_file(asking.code));
    let other = "Did you allow another file?".to_owned();
    let person = Actor::Person {
        person: PersonId::new(at(3), [8; 10]),
    };
    let event = |id: u8, actor: Option<Actor>, data: Data| {
        let event = Event::new(EventFields {
            id: EventId::new(at(10 + i64::from(id)), [id; 10]),
            at: at(10 + i64::from(id)),
            node: NodeId::new(at(3), [9; 10]),
            source: Source::Hive,
            run: None,
            agent: None,
            session: None,
            turn: None,
            actor,
            data,
        });
        serde_json::to_string(&event.expect("an event")).expect("JSON")
    };
    for (words, asks, is_known) in [
        ([&own, &other, &other], 2, true),
        ([&other, &own, &other], 2, true),
        ([&other, &other, &own], 2, false),
        ([&other, &own, &own], 1, false),
        ([&own, &own, &own], 0, false),
    ] {
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at(0), [8; 10])));
        let mut texts = Vec::new();
        for (nth, (item, words)) in (0_u8..).zip(items.iter().zip(words)) {
            let mut body = |text: &str| {
                let passed = Passed::through(&shop.sanitizer, text.as_bytes().to_vec());
                store.put(passed.expect("it passes")).expect("a reference")
            };
            let options = ["Yes", "No"].map(|text| NeedsYouOption {
                text: body(text),
                then: body("This follows."),
            });
            let raised = RaisedItem::new(RaisedItemFields {
                id: *item,
                kind: NeedsYouKind::Question {},
                question: body(words),
                options: options.into(),
                recommended: None,
                deadline: None,
            });
            let raised = Data::NeedsYouRaised(raised.expect("an item"));
            texts.push(event(2 * nth, None, raised));
            let answered = Data::NeedsYouAnswered(needs::Answered::new(*item, Some(YES), None));
            texts.push(event(2 * nth + 1, Some(person.clone()), answered));
        }
        store.append(texts).expect("the store takes the events");
        let mut inbox = Inbox::default();
        catch_up(&mut inbox, &store.reader(), None).expect("the inbox reads the log");
        asking.item = items[asks];
        let is = told(asking.clone(), &inbox, &store).is_known;
        assert_eq!(is, is_known, "{words:?}, the item {asks} asks");
    }
}

/// The event of the yes is of the person, and says the project and the question, and never the path.
#[test]
fn the_log_says_who_allowed_a_file_and_not_which_one() {
    let shop = Shop::new("files-event");
    let key = AllowKey::of(shop.home.folder())
        .expect("it reads")
        .expect("a key");
    let asking = Asking::of(shop.entry.clone(), &key, &Spent::default());
    let (person, node) = (PersonId::new(at(3), [8; 10]), NodeId::new(at(3), [9; 10]));
    let given = asking.given((Actor::Person { person }, at(3)), node);
    let event: Event = given.expect("an event");
    let told = serde_json::to_value(&event).expect("JSON");
    assert_eq!(told["kind"], "secret.file_allowed");
    assert_eq!(told["id"], json!(asking.yes.0));
    assert_eq!(
        told["data"],
        json!({ "project": shop.entry.project, "answered": asking.item })
    );
    assert!(!told.to_string().contains(".env.test"), "{told}");
    // Nobody else can say it.
    let rule = Actor::Rule {
        rule: "takes-all".parse().expect("a name"),
        project: None,
    };
    assert!(asking.given((rule, at(3)), node).is_err());
}
