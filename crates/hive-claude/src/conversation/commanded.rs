//! The lines of a command that the harness ran by itself, such as `/context`.
//!
//! The harness writes the command, and what it printed, as texts with marks around them. For the person the marks
//! say nothing, so they get the command as it was typed and the words that came back:
//!
//! | Line | What it gives |
//! |---|---|
//! | `user` of the harness's own, before the others, which tells the model what they are | passed |
//! | `user` of the source `local` with the name of the command and the words behind it | `/name words`, of the one whom the line names |
//! | `user` of the source `local` with what the command printed | the text, of the harness |
//! | `system`, `local_command` with either of the last two | the same |
//!
//! **A text is never enough.** Anybody can type these marks, so a `user` line is read so only where its field
//! `rowSource` says that the harness made it, and any other is a prompt as it stands.
//!
//! A compaction prints which hooks ran, each with the whole command behind it, which is no answer. The line says
//! that it repeats a summary, and then its first word alone is given.

use hive_adapter::{By, Line, Raw, What, Whose};

use super::{Fields, giver, is, items, object, string};

/// The line `user` of such a command, or `None` where it is a line like any other.
pub(super) fn user(fields: &Fields<'_>, whose: Whose) -> Option<Line> {
    let source = string(fields, "rowSource")?;
    let text = string(&object(fields, "message")?, "content")?;
    match source.as_str() {
        "harness" if is(fields, "isMeta", "true") => {
            inside(&text, "local-command-caveat").map(|_| Line::Passed)
        }
        "local" => {
            if let Some(typed) = typed(&text) {
                let what = What::Words(Raw::new(typed));
                return items(fields, vec![(giver(fields, whose), what)]);
            }
            let text = printed(&text)?;
            let is_of_a_compaction = is(fields, "repeatsCompactSummary", "true");
            let first = text.split_whitespace().next().unwrap_or_default();
            let text = if is_of_a_compaction { first } else { text };
            items(fields, vec![(By::Harness, What::Words(Raw::new(text)))])
        }
        _ => None,
    }
}

/// The `content` of a line `system` `local_command` without its marks, and whether a command printed it.
pub(super) fn system(content: &str) -> Option<(String, bool)> {
    let typed = typed(content).map(|typed| (typed, false));
    typed.or_else(|| printed(content).map(|text| (text.to_owned(), true)))
}

/// What a command printed, on either of its outputs.
fn printed(text: &str) -> Option<&str> {
    inside(text, "local-command-stdout").or_else(|| inside(text, "local-command-stderr"))
}

/// What stands between the two marks of this name, where nothing stands around them.
fn inside<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    let text = text.trim().strip_prefix('<')?.strip_prefix(name)?;
    let text = text.strip_prefix('>')?.strip_suffix('>')?;
    text.strip_suffix(name)?.strip_suffix("</")
}

/// The command as it was typed: its name, and the words behind it, which stand last.
fn typed(text: &str) -> Option<String> {
    let mut rest = text.trim();
    let mut name = None;
    while let Some((mark, behind)) = ["command-name", "command-message"].iter().find_map(|mark| {
        let behind = rest.strip_prefix(&format!("<{mark}>"))?;
        Some((*mark, behind))
    }) {
        let (held, behind) = behind.split_once(&format!("</{mark}>"))?;
        if mark == "command-name" {
            name = Some(held);
        }
        rest = behind.trim_start();
    }
    let words = if rest.is_empty() {
        ""
    } else {
        inside(rest, "command-args")?
    };
    let name = name.filter(|name| name.starts_with('/'))?;
    Some(format!("{name} {words}").trim_end().to_owned())
}
