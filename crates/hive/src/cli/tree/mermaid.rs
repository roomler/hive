//! `hive tree --mermaid`: a run's tree as Mermaid text, the fourth rendering of the cockpit, which
//! a run publishes into its ticket.
//!
//! ```text
//! flowchart TB
//!     a1["coordinator<br/>3h12m · $6.10"]
//!     a2["developer-1<br/>47m · $3.20"]
//!     a1 --> a2
//! ```
//!
//! Each agent is one node, `a<n>` by its card number, labelled with its name, its duration and its
//! cost, and each child is joined to its parent in the order of the tree. A label is quoted, and a
//! character that Mermaid reads in a label is written as its entity: `"` as `#quot;`, `<` as
//! `#lt;`, `>` as `#gt;`, `#` as `#35;`. The text is ASCII but for the separator `·` and what a
//! name holds, and ends with a line feed.

use std::collections::BTreeMap;

use hive_api::contract::views::RunTree;
use hive_tui::page::tree::branches;

use crate::cli::out::figure;
use crate::cli::out::text::printable;

/// The Mermaid text of a run's tree.
pub fn of(tree: &RunTree) -> String {
    let branches = branches(&tree.agents);
    let numbers: BTreeMap<_, u32> = branches
        .iter()
        .map(|branch| (branch.agent, branch.number))
        .collect();
    let mut text = String::from("flowchart TB\n");
    for (branch, view) in branches.iter().zip(&tree.agents) {
        text.push_str(&format!(
            "    a{}[\"{}<br/>{} \u{b7} {}\"]\n",
            branch.number,
            escaped(&printable(view.agent.name.as_str())),
            escaped(&figure::span(view.time.total)),
            escaped(&figure::money(&view.cost)),
        ));
    }
    for (branch, view) in branches.iter().zip(&tree.agents) {
        if let Some(parent) = view.agent.parent.and_then(|parent| numbers.get(&parent)) {
            text.push_str(&format!("    a{parent} --> a{}\n", branch.number));
        }
    }
    text
}

/// `text` with each character that Mermaid reads in a quoted label written as its entity.
pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '"' => out.push_str("#quot;"),
            '<' => out.push_str("#lt;"),
            '>' => out.push_str("#gt;"),
            '#' => out.push_str("#35;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mermaid_escapes_what_mermaid_reads_in_a_label() {
        assert_eq!(
            escaped(r#"say "hi" <b> #1"#),
            "say #quot;hi#quot; #lt;b#gt; #35;1"
        );
        assert_eq!(
            escaped("#quot;"),
            "#35;quot;",
            "an entity in a name stays text"
        );
        assert_eq!(escaped("coordinator"), "coordinator");
    }
}
