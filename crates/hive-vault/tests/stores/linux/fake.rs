//! A secret service of the test's own, served on a private bus, which answers as the test sets it
//! and counts what the store asked. It shows what a keyring of the test cannot be made to show:
//! an item that is locked in a collection that is not, a prompt that a call hands back, the answer
//! of the person to a prompt, and a service that refuses every session. It keeps nothing: every
//! search finds its one item, which holds an invented value.

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Poll, Waker};

use zbus::connection::Builder;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, block_on};

use super::calls::{OwnedObjectPath, OwnedValue, Step as _, Value};

/// The value that the item of the fake holds.
pub const VALUE: &[u8] = b"invented-value-of-the-fake";

const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const COLLECTION: &str = "/org/freedesktop/secrets/collection/fake";
const ITEM: &str = "/org/freedesktop/secrets/collection/fake/item";
const PROMPT: &str = "/org/freedesktop/secrets/prompt/fake";
const SESSION: &str = "/org/freedesktop/secrets/session/fake";
const NOTHING: &str = "/";

/// How the fake answers.
#[derive(Clone, Copy, Default, Debug)]
pub struct Setting {
    /// `OpenSession` is refused with `AccessDenied`.
    pub refuses_sessions: bool,
    /// No call to the service itself is answered.
    pub says_nothing: bool,
    /// The service leaves its name on the bus once a prompt is shown, and the prompt unanswered.
    pub leaves_at_prompt: bool,
    /// The item is locked; the collection never is.
    pub item_locked: bool,
    /// `CreateItem`, `Delete` and `Unlock` hand back a prompt.
    pub prompts: bool,
    /// The person dismisses a prompt that is shown.
    pub person_dismisses: bool,
}

/// What the store asked the fake.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Asked {
    /// Calls that were left without an answer.
    pub unanswered: usize,
    /// Calls of `Unlock`.
    pub unlocks: usize,
    /// Calls of `Prompt`, each a prompt shown to the person.
    pub prompts: usize,
    /// Calls of `Dismiss`.
    pub dismissals: usize,
    /// Calls of `GetSecret`.
    pub reads: usize,
    /// Calls of `CreateItem`.
    pub writes: usize,
}

#[derive(Default)]
struct State {
    setting: Setting,
    asked: Asked,
    first: Option<&'static str>,
    held: Option<Held>,
}

/// A prompt whose call is answered only once the person has answered.
struct Held {
    /// Told once the prompt is shown.
    shown: Sender<()>,
    /// Whether the person dismissed it, once they answered.
    dismissed: Option<bool>,
    waits: Option<Waker>,
}

type Shared = Arc<Mutex<State>>;

fn lock(state: &Shared) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn path(text: &'static str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(text).unwrap()
}

/// The prompt that a call hands back, or none.
fn prompt_of(state: &Shared) -> OwnedObjectPath {
    path(if lock(state).setting.prompts {
        PROMPT
    } else {
        NOTHING
    })
}

/// The fake on its bus, which owns the name of the secret service there while it lives.
pub struct Fake {
    state: Shared,
    _connection: Connection,
}

impl Fake {
    /// Serves the fake on the bus at `address`, set as `setting`.
    pub fn serve(address: &str, setting: Setting) -> Self {
        let state = Arc::new(Mutex::new(State {
            setting,
            asked: Asked::default(),
            first: None,
            held: None,
        }));
        // The builder takes the name once the objects are served and their calls are listened for. A
        // server that starts on a connection that is there says nothing of when it listens, and
        // the first call can come before.
        let builder = Builder::address(address)
            .step()
            .unwrap()
            .serve_at(
                SERVICE_PATH,
                Service {
                    state: state.clone(),
                },
            )
            .step()
            .unwrap()
            .serve_at(
                COLLECTION,
                Collection {
                    state: state.clone(),
                },
            )
            .step()
            .unwrap()
            .serve_at(
                ITEM,
                Item {
                    state: state.clone(),
                },
            )
            .step()
            .unwrap()
            .serve_at(
                PROMPT,
                Prompt {
                    state: state.clone(),
                },
            )
            .step()
            .unwrap()
            .serve_at(SESSION, Session)
            .step()
            .unwrap()
            .name("org.freedesktop.secrets")
            .step()
            .unwrap();
        let connection = block_on(builder.build()).unwrap();
        Self {
            state,
            _connection: connection,
        }
    }

    /// What the store asked so far.
    pub fn asked(&self) -> Asked {
        lock(&self.state).asked.clone()
    }

    /// The first call to the service itself, or none.
    pub fn first(&self) -> Option<&'static str> {
        lock(&self.state).first
    }

    /// From now on the call of a prompt is answered only once the person has answered
    /// ([`person_answers`](Self::person_answers)), and says a dismissal by an error with no signal.
    /// `shown` is told of each prompt.
    pub fn holds_prompts(&self, shown: Sender<()>) {
        lock(&self.state).held = Some(Held {
            shown,
            dismissed: None,
            waits: None,
        });
    }

    /// The person answers the prompt that is held, or dismisses it.
    pub fn person_answers(&self, dismissed: bool) {
        let waits = {
            let mut state = lock(&self.state);
            let held = state.held.as_mut().expect("prompts are held");
            held.dismissed = Some(dismissed);
            held.waits.take()
        };
        if let Some(waits) = waits {
            waits.wake();
        }
    }

    /// Sets how the person answers a prompt from now on.
    pub fn person_dismisses(&self, dismisses: bool) {
        lock(&self.state).setting.person_dismisses = dismisses;
    }
}

/// Never ends where the service says nothing.
async fn unanswered(state: &Shared) {
    if lock(state).setting.says_nothing {
        lock(state).asked.unanswered += 1;
        std::future::pending::<()>().await;
    }
}

struct Service {
    state: Shared,
}

#[zbus::interface(name = "org.freedesktop.Secret.Service")]
impl Service {
    async fn open_session(
        &self,
        _algorithm: String,
        _input: OwnedValue,
    ) -> zbus::fdo::Result<(Value<'static>, OwnedObjectPath)> {
        lock(&self.state).first.get_or_insert("OpenSession");
        unanswered(&self.state).await;
        if lock(&self.state).setting.refuses_sessions {
            return Err(zbus::fdo::Error::AccessDenied(
                "the fake refuses every session".to_owned(),
            ));
        }
        Ok((Value::from(""), path(SESSION)))
    }

    async fn read_alias(&self, _name: String) -> OwnedObjectPath {
        lock(&self.state).first.get_or_insert("ReadAlias");
        unanswered(&self.state).await;
        path(COLLECTION)
    }

    fn unlock(&self, _objects: Vec<OwnedObjectPath>) -> (Vec<OwnedObjectPath>, OwnedObjectPath) {
        lock(&self.state).asked.unlocks += 1;
        (Vec::new(), prompt_of(&self.state))
    }
}

struct Collection {
    state: Shared,
}

#[zbus::interface(name = "org.freedesktop.Secret.Collection")]
impl Collection {
    #[zbus(property)]
    fn locked(&self) -> bool {
        false
    }

    fn search_items(&self, _attributes: HashMap<String, String>) -> Vec<OwnedObjectPath> {
        vec![path(ITEM)]
    }

    fn create_item(
        &self,
        _properties: HashMap<String, OwnedValue>,
        _secret: (OwnedObjectPath, Vec<u8>, Vec<u8>, String),
        _replace: bool,
    ) -> (OwnedObjectPath, OwnedObjectPath) {
        lock(&self.state).asked.writes += 1;
        (path(NOTHING), prompt_of(&self.state))
    }
}

struct Item {
    state: Shared,
}

#[zbus::interface(name = "org.freedesktop.Secret.Item")]
impl Item {
    #[zbus(property)]
    fn locked(&self) -> bool {
        lock(&self.state).setting.item_locked
    }

    fn get_secret(
        &self,
        session: OwnedObjectPath,
    ) -> ((OwnedObjectPath, Vec<u8>, Vec<u8>, String),) {
        lock(&self.state).asked.reads += 1;
        ((
            session,
            Vec::new(),
            VALUE.to_vec(),
            "application/octet-stream".to_owned(),
        ),)
    }

    fn delete(&self) -> OwnedObjectPath {
        prompt_of(&self.state)
    }
}

/// What the person answers to a prompt that is held, once they do, or none where prompts are not.
async fn held(state: &Shared) -> Option<bool> {
    let _ = lock(state).held.as_ref()?.shown.send(());
    std::future::poll_fn(|cx| {
        let mut state = lock(state);
        let Some(held) = state.held.as_mut() else {
            return Poll::Ready(None);
        };
        if held.dismissed.is_none() {
            held.waits = Some(cx.waker().clone());
            return Poll::Pending;
        }
        Poll::Ready(held.dismissed)
    })
    .await
}

struct Prompt {
    state: Shared,
}

#[zbus::interface(name = "org.freedesktop.Secret.Prompt")]
impl Prompt {
    async fn prompt(
        &self,
        _window_id: String,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> zbus::fdo::Result<()> {
        let (leaves, dismissed) = {
            let mut state = lock(&self.state);
            state.asked.prompts += 1;
            (
                state.setting.leaves_at_prompt,
                state.setting.person_dismisses,
            )
        };
        if leaves {
            connection.release_name("org.freedesktop.secrets").await?;
            return Ok(());
        }
        let dismissed = match held(&self.state).await {
            Some(true) => {
                return Err(zbus::fdo::Error::Failed(
                    "the person dismissed it".to_owned(),
                ));
            }
            Some(false) => false,
            None => dismissed,
        };
        Self::completed(&emitter, dismissed, Value::from("")).await?;
        Ok(())
    }

    fn dismiss(&self) {
        lock(&self.state).asked.dismissals += 1;
    }

    #[zbus(signal)]
    async fn completed(
        emitter: &SignalEmitter<'_>,
        dismissed: bool,
        result: Value<'_>,
    ) -> zbus::Result<()>;
}

struct Session;

#[zbus::interface(name = "org.freedesktop.Secret.Session")]
impl Session {
    fn close(&self) {}
}
