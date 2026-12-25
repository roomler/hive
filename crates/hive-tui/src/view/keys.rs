//! The keys of the cockpit. There is no mouse in the first version: the terminal keeps its own
//! selection and copy.
//!
//! A key reaches the cockpit as a [`Key`], whatever the terminal sent: the binary reads the
//! terminal's events and passes on a press or a repeat, never a release, which Windows reports as
//! well (`crate::term`). Each command has a letter and, where the terminal has one, a key of its
//! own, since a multiplexer or a remote shell may change what an arrow sends. Esc only closes,
//! since over a slow remote shell the start of an arrow's sequence can arrive alone and read as Esc.

/// A key as the cockpit reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    /// The arrow up.
    Up,
    /// The arrow down.
    Down,
    /// The arrow left.
    Left,
    /// The arrow right.
    Right,
    /// Enter with nothing held.
    Enter,
    /// Enter with a key held, as Shift or Alt: a new line to a field, and never a yes.
    Line,
    /// Backspace.
    Backspace,
    /// Delete.
    Delete,
    /// Escape.
    Esc,
    /// Tab.
    Tab,
    /// Shift and Tab.
    BackTab,
    /// Page up.
    PageUp,
    /// Page down.
    PageDown,
    /// Home.
    Home,
    /// End.
    End,
    /// The space bar.
    Space,
    /// A character, with Shift where it was held.
    Char(char),
    /// A character with Control held: `Ctrl('c')`.
    Ctrl(char),
    /// Any other key: a function key, a letter with Alt. Nothing is bound to it, and
    /// the page passes over it. A panel hears of it, since to a question it is another key.
    Other,
}

impl Key {
    /// Whether nothing on the page is bound to it: only a panel and a field that the person types into hear
    /// of it.
    pub fn is_for_text(self) -> bool {
        matches!(
            self,
            Self::Line | Self::Backspace | Self::Delete | Self::Other
        )
    }
}

/// A key and what it does, for the key line at the bottom of the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Binding {
    /// The keys, as the line writes them: `j k`.
    pub keys: &'static str,
    /// What they do: `move`.
    pub does: &'static str,
}

/// The key line of the first screen: the first key of every command of the page, the one that
/// [`EVERY`] names first. The keys of the picker stand in the picker, and every key in [`EVERY`],
/// which `?` shows. Where the line does not fit the screen, the words give way in the order of
/// [`GIVE_WAY`], and the keys stand.
pub const BINDINGS: &[Binding] = &[
    Binding {
        keys: "j k",
        does: "move",
    },
    Binding {
        keys: "l h",
        does: "open close",
    },
    Binding {
        keys: "enter",
        does: "details",
    },
    CONVERSATION,
    Binding {
        keys: "g G",
        does: "first last",
    },
    Binding {
        keys: "ctrl+u ctrl+d",
        does: "screen",
    },
    Binding {
        keys: "i",
        does: "inbox",
    },
    Binding {
        keys: "p",
        does: "projects",
    },
    Binding {
        keys: "?",
        does: "keys",
    },
    Binding {
        keys: "x",
        does: "back",
    },
    Binding {
        keys: "q",
        does: "quit",
    },
];

/// The bindings of the key line, by their keys, in the order in which their words give way where
/// the line does not fit: those of the keys that move first. The words of the keys of the extensions
/// give way after them, the last first, and those of [`LAST`] after all others.
pub const GIVE_WAY: &[&str] = &[
    "j k",
    "g G",
    "ctrl+u ctrl+d",
    "l h",
    "enter",
    "c",
    "x",
    "?",
    "p",
];

/// The bindings whose words give way last, in their order: how to the inbox, and how to leave.
pub const LAST: &[&str] = &["i", "q"];

/// The key that opens a conversation, as the key line names it. It is named only where the
/// installation gives conversations ([`crate::page::Page::conversations`]).
pub const CONVERSATION: Binding = Binding {
    keys: "c",
    does: "conversation",
};

/// Every key of the view and what it does, as `?` shows them. The letter of a command stands first,
/// since it is the key that reaches the cockpit through a multiplexer and a remote shell alike.
pub const EVERY: &[Binding] = &[
    Binding {
        keys: "j k  down up",
        does: "the row below, the row above",
    },
    Binding {
        keys: "l h  right left",
        does: "open a subtree or go into it, close it or go to its parent",
    },
    Binding {
        keys: "enter",
        does: "the details of a card, or the card of an item that needs you",
    },
    Binding {
        keys: CONVERSATION.keys,
        does: "the conversation of the row, as it is written: enter opens a long text",
    },
    Binding {
        keys: "g G  home end",
        does: "the first row, the last row",
    },
    Binding {
        keys: "ctrl+u ctrl+d  pgup pgdn",
        does: "a screen up, a screen down",
    },
    Binding {
        keys: "i",
        does: "the inbox: every item that needs you",
    },
    Binding {
        keys: "p",
        does: "the projects: space chooses, a takes all, enter narrows",
    },
    Binding {
        keys: "?",
        does: "these keys",
    },
    Binding {
        keys: "x  esc",
        does: "close what is open over the page",
    },
    Binding {
        keys: "q  ctrl+c",
        does: "quit",
    },
];

/// What a key asks of the view.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    /// The row above.
    Up,
    /// The row below.
    Down,
    /// Open the subtree of the row, or go to the first child of an open one.
    Open,
    /// Close the subtree of the row, or go to the parent of a closed one.
    Close,
    /// Open the details of the card, or go to the card of a needs-you item.
    Details,
    /// The conversation of the session of the row.
    Conversation,
    /// The inbox: every item that needs the person, as a list.
    Inbox,
    /// The picker of projects.
    Projects,
    /// Every key and what it does.
    Keys,
    /// Close what is open over the page.
    Back,
    /// The first row.
    Top,
    /// The last row.
    Bottom,
    /// A screen up.
    PageUp,
    /// A screen down.
    PageDown,
    /// In the picker: choose the project, or take it out.
    Toggle,
    /// In the picker: every project.
    All,
    /// Leave the cockpit, and leave the terminal as it was found.
    Quit,
}

/// The command of a key, or `None` for a key that the view does not bind, which goes to the
/// extensions ([`crate::extend`]), but for those of [`Key::is_for_text`], which stop at the cockpit. `picking` is whether the picker of projects is open, where the
/// space bar and `a` choose.
///
/// Every command has a key that a terminal sends as one byte that starts no other key's sequence:
/// a letter, a letter with Control, Enter or the space bar. The arrows, the keys of a page and
/// Home and End are sequences, which a multiplexer or a remote shell may change, and Esc is the
/// start of every such sequence, so none of them is the only key of a command.
pub fn command(key: Key, picking: bool) -> Option<Command> {
    match key {
        Key::Up | Key::Char('k') => Some(Command::Up),
        Key::Down | Key::Char('j') => Some(Command::Down),
        Key::Right | Key::Char('l') => Some(Command::Open),
        Key::Left | Key::Char('h') => Some(Command::Close),
        Key::Enter => Some(Command::Details),
        Key::Char('c') => Some(Command::Conversation),
        Key::Char('i') => Some(Command::Inbox),
        Key::Char('p') => Some(Command::Projects),
        Key::Char('?') => Some(Command::Keys),
        Key::Esc | Key::Char('x') => Some(Command::Back),
        Key::Home | Key::Char('g') => Some(Command::Top),
        Key::End | Key::Char('G') => Some(Command::Bottom),
        Key::PageUp | Key::Ctrl('u') => Some(Command::PageUp),
        Key::PageDown | Key::Ctrl('d') => Some(Command::PageDown),
        Key::Space if picking => Some(Command::Toggle),
        Key::Char('a') if picking => Some(Command::All),
        Key::Char('q') | Key::Ctrl('c') => Some(Command::Quit),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every command of the view, by its name in the code.
    const COMMANDS: [Command; 17] = [
        Command::Up,
        Command::Down,
        Command::Open,
        Command::Close,
        Command::Details,
        Command::Conversation,
        Command::Inbox,
        Command::Projects,
        Command::Keys,
        Command::Back,
        Command::Top,
        Command::Bottom,
        Command::PageUp,
        Command::PageDown,
        Command::Toggle,
        Command::All,
        Command::Quit,
    ];

    /// The keys that a terminal sends as one byte that starts no other key's sequence: every
    /// printable letter of ASCII, each with Control, Enter and the space bar.
    fn one_byte_keys() -> Vec<Key> {
        let mut keys = vec![Key::Enter, Key::Space];
        for byte in 0x21_u8..0x7f {
            keys.push(Key::Char(char::from(byte)));
        }
        for byte in b'a'..=b'z' {
            keys.push(Key::Ctrl(char::from(byte)));
        }
        keys
    }

    #[test]
    fn every_command_has_a_letter() {
        // The test names the commands by hand, so a new one that it does not name fails here.
        let named = |command: Command| match command {
            Command::Up
            | Command::Down
            | Command::Open
            | Command::Close
            | Command::Details
            | Command::Conversation
            | Command::Inbox
            | Command::Projects
            | Command::Keys
            | Command::Back
            | Command::Top
            | Command::Bottom
            | Command::PageUp
            | Command::PageDown
            | Command::Toggle
            | Command::All
            | Command::Quit => COMMANDS.contains(&command),
        };
        for command in COMMANDS {
            assert!(named(command));
            let letters: Vec<Key> = one_byte_keys()
                .into_iter()
                .filter(|key| {
                    [false, true]
                        .into_iter()
                        .any(|picking| super::command(*key, picking) == Some(command))
                })
                .collect();
            assert!(
                !letters.is_empty(),
                "{command:?} has no key of one byte: an arrow, a key of a page and Esc are sequences that a multiplexer or a slow shell may change"
            );
        }
    }

    #[test]
    fn esc_only_closes() {
        for picking in [false, true] {
            assert_eq!(command(Key::Esc, picking), Some(Command::Back));
        }
    }

    #[test]
    fn the_space_bar_and_a_choose_only_in_the_picker() {
        assert_eq!(command(Key::Space, false), None);
        assert_eq!(command(Key::Char('a'), false), None);
        assert_eq!(command(Key::Space, true), Some(Command::Toggle));
        assert_eq!(command(Key::Char('a'), true), Some(Command::All));
    }

    /// Every key that a terminal can send to the cockpit: those of one byte, and the sequences.
    fn every_key() -> Vec<Key> {
        let mut keys = one_byte_keys();
        keys.extend([
            Key::Up,
            Key::Down,
            Key::Left,
            Key::Right,
            Key::Esc,
            Key::Tab,
            Key::BackTab,
            Key::PageUp,
            Key::PageDown,
            Key::Home,
            Key::End,
            Key::Other,
        ]);
        keys
    }

    /// The key that a table of keys names: `j`, `G`, `enter`, `ctrl+u`, `pgdn`.
    fn key_of(name: &str) -> Key {
        match name {
            "up" => Key::Up,
            "down" => Key::Down,
            "left" => Key::Left,
            "right" => Key::Right,
            "enter" => Key::Enter,
            "esc" => Key::Esc,
            "home" => Key::Home,
            "end" => Key::End,
            "pgup" => Key::PageUp,
            "pgdn" => Key::PageDown,
            "space" => Key::Space,
            _ => {
                let (ctrl, letter) = name
                    .strip_prefix("ctrl+")
                    .map_or((false, name), |letter| (true, letter));
                let mut chars = letter.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if ctrl => Key::Ctrl(c),
                    (Some(c), None) => Key::Char(c),
                    _ => panic!("a table names a key that the test does not know: {name:?}"),
                }
            }
        }
    }

    /// The keys that a table names, in its order.
    fn named(table: &[Binding]) -> Vec<Key> {
        table
            .iter()
            .flat_map(|binding| binding.keys.split_whitespace())
            .map(key_of)
            .collect()
    }

    #[test]
    fn the_list_of_keys_names_every_key_that_is_bound_and_no_other() {
        let every = named(EVERY);
        for key in every_key() {
            if let Some(does) = command(key, false) {
                assert!(
                    every.contains(&key),
                    "{key:?} is bound to {does:?} and the list of keys does not name it"
                );
            }
        }
        for key in &every {
            assert!(
                command(*key, false).is_some(),
                "the list of keys names {key:?}, which is not bound"
            );
        }
        for binding in BINDINGS.iter().chain(EVERY) {
            assert!(!binding.keys.is_empty() && !binding.does.is_empty());
        }
    }

    #[test]
    fn the_key_line_names_the_first_key_of_every_command_of_the_page() {
        let every = named(EVERY);
        let line = named(BINDINGS);
        let first = |command: Command| {
            every
                .iter()
                .copied()
                .find(|key| super::command(*key, false) == Some(command))
        };
        // The space bar and `a` act in the picker alone, which names them on its own line.
        for command in COMMANDS
            .into_iter()
            .filter(|command| !matches!(command, Command::Toggle | Command::All))
        {
            let key = first(command)
                .unwrap_or_else(|| panic!("the list of keys names no key of {command:?}"));
            assert!(
                line.contains(&key),
                "the key line does not name {key:?}, the first key of {command:?}"
            );
        }
        for key in &line {
            let command = command(*key, false)
                .unwrap_or_else(|| panic!("the key line names {key:?}, which is not bound"));
            assert_eq!(
                first(command),
                Some(*key),
                "the key line names the first key of {command:?}"
            );
        }
        let mut order: Vec<&str> = [GIVE_WAY, LAST].concat();
        let mut keys: Vec<&str> = BINDINGS.iter().map(|binding| binding.keys).collect();
        order.sort_unstable();
        keys.sort_unstable();
        assert_eq!(
            order, keys,
            "the order of giving way names every binding of the key line once"
        );
    }
}
