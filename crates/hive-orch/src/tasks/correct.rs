//! What was given wrongly is put right: another title, and a tick taken back.

use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::event::task::{ItemUnchecked, Retitled};
use hive_core::task::{ChecklistItemId, TaskStatus};
use hive_core::time::Timestamp;

use super::{Asker, Held, Refusal, is_checked};

/// The event that gives a task another title, with the time at which it is written, by the clock, or
/// `None` where it has that title already.
///
/// # Errors
///
/// The title says what is to be done, so whoever gives work gives it: the person and the head of the
/// run. A title that the person gave is theirs, and no agent changes it.
pub fn retitle(
    held: &Held,
    asker: &Asker<'_>,
    title: BodyRef,
    clock: Timestamp,
) -> Result<Option<(Timestamp, Retitled)>, Refusal> {
    held.within(asker)?;
    if !asker.leads() {
        return Err(Refusal::TitleOfLead);
    }
    if !asker.is_person() && matches!(held.titled_by, Some(Actor::Person { .. })) {
        return Err(Refusal::TitleOfPerson);
    }
    if held.task.title.as_ref() == Some(&title) {
        return Ok(None);
    }
    let task = held.task.id;
    Ok(Some((held.next(clock), Retitled { task, title })))
}

/// The event that takes the tick of a line back, with the time at which it is written, by the clock.
/// The line is open again and is ticked by the one that it names.
///
/// # Errors
///
/// Only the person takes a tick back, whoever gave it. A task that is closed is taken up again
/// first: a done one is ticked anew then anyway, and a done task never stands with a line open.
pub fn untick(
    held: &Held,
    asker: &Asker<'_>,
    line: ChecklistItemId,
    clock: Timestamp,
) -> Result<(Timestamp, ItemUnchecked), Refusal> {
    held.within(asker)?;
    if !asker.is_person() {
        return Err(Refusal::UntickOfPerson);
    }
    let mut lines = held.task.checklist.iter();
    let item = (lines.find(|item| item.id == line)).ok_or(Refusal::NoLine(line))?;
    if [TaskStatus::Done, TaskStatus::Dropped].contains(&held.task.status) {
        return Err(Refusal::Closed);
    }
    let tick = held.ticks.get(&line).filter(|_| is_checked(item));
    let tick = *tick.ok_or(Refusal::NotChecked)?;
    let task = held.task.id;
    let unchecked = ItemUnchecked {
        task,
        item: line,
        tick,
    };
    Ok((held.next(clock), unchecked))
}
