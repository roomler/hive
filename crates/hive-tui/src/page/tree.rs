//! The order of a run's tree on the screen, and the branch that leads to each card.
//!
//! The order is the one of the API (`RunTree::agents`): a child after its parent. The glyphs are
//! those of `hive tree`: `|- ` before each child but the last of its parent, `` `- `` before the
//! last, and `|  ` or three blanks below them, so that the tree reads alike in the cockpit and on
//! the command line. The number of a card is its place in that order, from 1. The command line
//! numbers its cards by the same rule (B15).

use hive_api::contract::views::AgentView;
use hive_core::id::AgentId;

/// One card of the tree, as the screen places it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Branch {
    /// The agent of the card.
    pub agent: AgentId,
    /// The number of the card: its place in the order of the tree, from 1.
    pub number: u32,
    /// How many parents lie above it: 0 for a root.
    pub depth: u32,
    /// The glyphs before its name, as `|  |- `, empty for a root.
    pub prefix: String,
    /// How many children it has, so that the view can close its subtree.
    pub children: u32,
}

/// The cards of a tree in its order, each with the branch that leads to it.
pub fn branches(agents: &[AgentView]) -> Vec<Branch> {
    let mut rows = Vec::with_capacity(agents.len());
    // The agents above the row, from the top, each with whether it is the last of its siblings.
    let mut open: Vec<(AgentId, bool)> = Vec::new();
    for (at, view) in agents.iter().enumerate() {
        while open
            .last()
            .is_some_and(|(parent, _)| Some(*parent) != view.agent.parent)
        {
            open.pop();
        }
        let last = !agents[at + 1..]
            .iter()
            .any(|later| later.agent.parent == view.agent.parent);
        let mut prefix = String::new();
        for (_, ended) in open.iter().skip(1) {
            prefix.push_str(if *ended { "   " } else { "|  " });
        }
        if !open.is_empty() {
            prefix.push_str(if last { "`- " } else { "|- " });
        }
        let children = agents
            .iter()
            .filter(|other| other.agent.parent == Some(view.agent.id))
            .count();
        rows.push(Branch {
            agent: view.agent.id,
            number: u32::try_from(at + 1).unwrap_or(u32::MAX),
            depth: u32::try_from(open.len()).unwrap_or(u32::MAX),
            prefix,
            children: u32::try_from(children).unwrap_or(u32::MAX),
        });
        open.push((view.agent.id, last));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::sample::agent_view;
    use proptest::prelude::*;

    /// The agents of a tree whose agent `i` has the parent `parents[i - 1]` among the agents
    /// before it, in the order of the API: a parent before its children, each subtree whole, and
    /// siblings in the order of their numbers. Each with its parent's place in that order.
    fn tree(parents: &[usize]) -> Vec<(usize, Option<usize>)> {
        let count = parents.len() + 1;
        let parent_of = |agent: usize| (agent > 0).then(|| parents[agent - 1]);
        let mut order = Vec::new();
        let mut stack = vec![0];
        while let Some(agent) = stack.pop() {
            order.push(agent);
            let mut children: Vec<usize> = (0..count)
                .filter(|child| parent_of(*child) == Some(agent))
                .collect();
            children.reverse();
            stack.extend(children);
        }
        order
            .into_iter()
            .map(|agent| (agent, parent_of(agent)))
            .collect()
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn the_branches_of_a_tree_follow_its_parents(
            picks in proptest::collection::vec(any::<u16>(), 0..24),
        ) {
            let parents: Vec<usize> = picks
                .iter()
                .enumerate()
                .map(|(at, pick)| usize::from(*pick) % (at + 1))
                .collect();
            let order = tree(&parents);
            let number = |agent: usize| u16::try_from(agent + 100).expect("a small number");
            let views: Vec<AgentView> = order
                .iter()
                .map(|(agent, parent)| agent_view(number(*agent), parent.map(number)))
                .collect();
            let rows = branches(&views);
            prop_assert_eq!(rows.len(), views.len());
            let place = |agent: usize| order.iter().position(|(other, _)| *other == agent);
            for (at, ((agent, parent), row)) in order.iter().zip(&rows).enumerate() {
                prop_assert_eq!(row.number as usize, at + 1, "a card's number is its place, from 1");
                prop_assert_eq!(row.agent, views[at].agent.id);
                // Its depth is the count of its ancestors, and its prefix three columns for each.
                let mut depth = 0;
                let mut above = *parent;
                while let Some(ancestor) = above {
                    depth += 1;
                    above = order[place(ancestor).expect("an ancestor is in the tree")].1;
                }
                prop_assert_eq!(row.depth, depth);
                prop_assert_eq!(row.prefix.len(), 3 * depth as usize);
                let children = order.iter().filter(|(_, of)| *of == Some(*agent)).count();
                prop_assert_eq!(row.children as usize, children);
                if let Some(parent) = parent {
                    // `- before the last child of its parent, |- before the others.
                    let later_sibling = order[at + 1..].iter().any(|(_, of)| *of == Some(*parent));
                    let glyph = if later_sibling { "|- " } else { "`- " };
                    prop_assert!(row.prefix.ends_with(glyph), "{:?} ends with {glyph:?}", row.prefix);
                    // A row stands below its parent's row, inside the parent's subtree.
                    prop_assert!(place(*parent).is_some_and(|of| of < at), "a parent stands above its child");
                } else {
                    prop_assert_eq!(&row.prefix, "");
                }
            }
        }
    }
}
