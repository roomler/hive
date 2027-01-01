//! The question of the order as an event of the log ([`raised`]), and the event that closes an item
//! which asks nothing any more ([`closed`]).

use hive_core::clock::draw;
use hive_core::event::needs::{Expired, Withdrawn};
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::needs::{NeedsYouId, NeedsYouOption, RaisedItem, RaisedItemFields};
use hive_router::accounts::Item;
use hive_store::contract::Blobs;

use super::known::{Ended, Over};
use crate::daemon::inbox::{Around, Unwritten, Words};

/// The event that raises `item`, at the time of the clock.
///
/// It stands at no run, agent or session: the question is about an account, and its answer holds for
/// everything that Hive starts. Words that the sanitizer does not pass stay out of the store, and the
/// kind of the item still names both accounts and the window.
pub fn raised(item: Item, blobs: &mut dyn Blobs, around: &Around<'_>) -> Result<Event, Unwritten> {
    let entropy = around.entropy;
    let mut body = |words: &str| Words::of(around.sanitizer, words).body(&mut *blobs, entropy);
    let question = body(&item.question)?;
    let mut options = Vec::with_capacity(item.options.len());
    for (text, then) in &item.options {
        options.push(NeedsYouOption {
            text: body(text)?,
            then: body(then)?,
        });
    }
    let raised = RaisedItem::new(RaisedItemFields {
        id: draw(around.clock, entropy)
            .map_err(Unwritten::NoEntropy)?
            .id(NeedsYouId::new),
        kind: item.kind,
        question,
        options,
        recommended: item.recommended,
        deadline: item.deadline,
    })
    .map_err(Unwritten::Item)?;
    event(Data::NeedsYouRaised(raised), around)
}

/// The event that closes an item which asks nothing any more: it expired where its time ended it, and is
/// withdrawn with the event that took its cause away otherwise.
pub fn closed(over: Over, around: &Around<'_>) -> Result<Event, Unwritten> {
    let item = over.item;
    let data = match over.by {
        Ended::Time => Data::NeedsYouExpired(Expired { item }),
        Ended::Cause(cause) => Data::NeedsYouWithdrawn(Withdrawn { item, cause }),
    };
    event(data, around)
}

/// An event of Hive about the installation, at the time of the clock.
fn event(data: Data, around: &Around<'_>) -> Result<Event, Unwritten> {
    Event::new(EventFields {
        id: draw(around.clock, around.entropy)
            .map_err(Unwritten::NoEntropy)?
            .id(EventId::new),
        at: around.clock.now(),
        node: around.node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: None,
        data,
    })
    .map_err(Unwritten::Event)
}
