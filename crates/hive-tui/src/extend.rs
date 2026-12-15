//! How the parts of other blocks reach the cockpit: keys, panels over the page, and calls of the
//! API. Steering (B38) and launching (B50) build theirs in their own folders, `actions/` and
//! `launch/`, and each adds one line to [`crate::EXTENSIONS`].
//!
//! Every action is a call of the API with an actor, as on every surface: an extension never writes
//! anything itself. It answers a key with a call ([`Reply::Ask`]) or with a panel ([`Panel`]) that
//! takes keys until it closes or asks. The cockpit makes the call through the client of the
//! binary, and loads again when it is answered. A panel draws as lines of text, so an extension
//! needs no type of the library that draws.

use crate::page::Page;
use crate::view::Selected;
use crate::view::keys::{Binding, Key};

/// A part of another block in the cockpit.
pub trait Extension: Sync {
    /// The keys that it binds, for the key line. A key that the view binds never reaches it.
    fn bindings(&self) -> &'static [Binding];

    /// What a key does on the selected row, or `None` where it does not take the key.
    fn on_key(&self, key: Key, selected: Option<&Selected>, page: &Page) -> Option<Reply>;
}

/// What an extension does with a key.
pub enum Reply {
    /// It calls the API.
    Ask(Ask),
    /// It opens a panel over the page.
    Open(Box<dyn Panel>),
}

/// A panel of an extension over the page, as a question with its options, or the exact command
/// that attaches to a session.
pub trait Panel: Send {
    /// The title of its frame.
    fn title(&self) -> String;

    /// Its lines at this width. A line longer than the width is cut.
    fn lines(&self, width: u16) -> Vec<String>;

    /// What a key does. Esc closes every panel before it reaches this.
    fn on_key(&mut self, key: Key) -> PanelStep;
}

/// What a key does in a panel.
pub enum PanelStep {
    /// The panel stays, and is drawn again.
    Stay,
    /// The panel closes.
    Close,
    /// The panel closes, and the cockpit calls the API.
    Ask(Ask),
}

/// A call of the API that an extension asks for: its method, its target, and its body.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ask {
    /// The method: `POST`, `PUT`, `PATCH` or `DELETE`.
    pub method: &'static str,
    /// The path with its query.
    pub target: String,
    /// The body, JSON.
    pub body: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::view::tests::{agent, block, cards, page, run};
    use crate::view::{Overlay, Step, View};

    /// An extension that binds `z` and `y`, and keeps every key that reached it.
    struct Stop {
        reached: Mutex<Vec<Key>>,
    }

    /// A call that stops the run of the selected row.
    fn stop(run: &str) -> Ask {
        Ask {
            method: "POST",
            target: format!("/v1/runs/{run}/stop"),
            body: b"{}".to_vec(),
        }
    }

    impl Extension for Stop {
        fn bindings(&self) -> &'static [Binding] {
            &[Binding {
                keys: "z",
                does: "stop",
            }]
        }

        fn on_key(&self, key: Key, selected: Option<&Selected>, page: &Page) -> Option<Reply> {
            let _ = page;
            self.reached.lock().unwrap().push(key);
            match key {
                Key::Char('z') => {
                    let run = selected?.run()?;
                    Some(Reply::Ask(stop(&run.to_string())))
                }
                Key::Char('y') => Some(Reply::Open(Box::new(Question))),
                _ => None,
            }
        }
    }

    /// An extension after [`Stop`], which takes every key.
    struct Greedy;

    impl Extension for Greedy {
        fn bindings(&self) -> &'static [Binding] {
            &[]
        }

        fn on_key(&self, key: Key, _: Option<&Selected>, _: &Page) -> Option<Reply> {
            Some(Reply::Ask(Ask {
                method: "POST",
                target: format!("/v1/greedy/{key:?}"),
                body: Vec::new(),
            }))
        }
    }

    /// A panel that asks on `1`, and stays on every other key.
    struct Question;

    impl Panel for Question {
        fn title(&self) -> String {
            "keep the retry?".to_owned()
        }

        fn lines(&self, width: u16) -> Vec<String> {
            let _ = width;
            vec!["1 yes".to_owned(), "2 no".to_owned()]
        }

        fn on_key(&mut self, key: Key) -> PanelStep {
            match key {
                Key::Char('1') => PanelStep::Ask(stop("answer")),
                Key::Char('2') => PanelStep::Close,
                _ => PanelStep::Stay,
            }
        }
    }

    #[test]
    fn an_extension_takes_a_key_that_the_view_does_not_bind() {
        let page = page(Vec::new(), vec![block(1, true, cards(1, &[0]))]);
        let first = Stop {
            reached: Mutex::new(Vec::new()),
        };
        let extensions: [&dyn Extension; 2] = [&first, &Greedy];
        let mut view = View::new();

        // A key that the view binds never reaches an extension.
        assert_eq!(
            view.on_key(Key::Char('j'), &page, &[], &extensions),
            Step::Redraw
        );
        assert!(first.reached.lock().unwrap().is_empty());

        // A key that it does not bind goes to the first extension, with the selected row.
        let step = view.on_key(Key::Char('z'), &page, &[], &extensions);
        assert_eq!(step, Step::Ask(stop(&run(1).to_string())));
        assert_eq!(*first.reached.lock().unwrap(), [Key::Char('z')]);

        // A key that the first does not take goes to the next.
        let step = view.on_key(Key::Char('w'), &page, &[], &extensions);
        assert!(matches!(step, Step::Ask(Ask { target, .. }) if target.contains("greedy")));

        // With no extension, a key that nothing binds does nothing.
        assert_eq!(view.on_key(Key::Char('w'), &page, &[], &[]), Step::Nothing);
    }

    #[test]
    fn a_panel_of_an_extension_takes_the_keys_until_it_closes_or_asks() {
        let page = page(Vec::new(), vec![block(1, true, cards(1, &[0]))]);
        let first = Stop {
            reached: Mutex::new(Vec::new()),
        };
        let extensions: [&dyn Extension; 1] = [&first];
        let mut view = View::new();
        view.selected = Some(Selected::Card(run(1), agent(1, 0)));

        assert_eq!(
            view.on_key(Key::Char('y'), &page, &[], &extensions),
            Step::Redraw
        );
        assert!(matches!(view.overlay, Some(Overlay::Panel(_))));
        // A key that the view binds goes to the panel, and does not move the selection.
        assert_eq!(
            view.on_key(Key::Char('k'), &page, &[], &extensions),
            Step::Redraw
        );
        assert_eq!(view.selected, Some(Selected::Card(run(1), agent(1, 0))));
        // The panel asks, and closes.
        assert_eq!(
            view.on_key(Key::Char('1'), &page, &[], &extensions),
            Step::Ask(stop("answer"))
        );
        assert!(view.overlay.is_none());

        // Esc closes a panel before it reaches it, and Ctrl+C quits.
        view.on_key(Key::Char('y'), &page, &[], &extensions);
        assert_eq!(view.on_key(Key::Esc, &page, &[], &extensions), Step::Redraw);
        assert!(view.overlay.is_none());
        view.on_key(Key::Char('y'), &page, &[], &extensions);
        assert_eq!(
            view.on_key(Key::Ctrl('c'), &page, &[], &extensions),
            Step::Quit
        );
    }
}
