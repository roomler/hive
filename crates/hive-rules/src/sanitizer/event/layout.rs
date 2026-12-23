//! Where the strings of an event stand: in which field, and in which item of which list.

use std::collections::BTreeMap;
use std::ops::Range;

use super::super::places::{Token, tokens};
use super::super::strings::whole;

/// The order that the reader of a list of an event wants of its items.
pub(super) struct Order {
    /// The field of an item of the list.
    pub(super) list: &'static str,
    /// The members of an item that come before the names in the order. They are words of closed lists
    /// and ids, which no value gives way in, so items that differ in them stand in their order.
    pub(super) within: &'static [&'static str],
    /// The members by which the items are in order, the first of them first.
    pub(super) by: &'static [&'static str],
}

/// Each list of the events whose items a reader wants in an order that names from outside take part
/// in. A test holds it against the readers of all kinds.
pub(super) const ORDERED: [Order; 5] = [
    Order {
        list: "/data/billing/conditions/*",
        within: &[],
        by: &["/name"],
    },
    Order {
        list: "/data/billing/uses/*",
        within: &[],
        by: &["/unit"],
    },
    Order {
        list: "/data/definitions/*",
        within: &["/kind", "/origin"],
        by: &["/role", "/version"],
    },
    Order {
        list: "/data/inputs/*",
        within: &[],
        by: &["/name"],
    },
    Order {
        list: "/data/outputs/*",
        within: &[],
        by: &["/name"],
    },
];

/// Where a string or a scalar of an event stands.
pub(super) struct Spot {
    pub(super) token: Token,
    /// The names of the members that lead to it, with `*` for an item of a list, as
    /// `/data/outputs/*/name`, and behind the name of a member itself `#`.
    pub(super) field: String,
    /// The innermost list that it stands in, by its number, and its item there.
    pub(super) item: Option<(usize, usize)>,
}

/// The strings and the scalars of an event in their order, and the items of its lists. A list has its
/// number by where it begins, so that one inside another has the higher one.
pub(super) struct Layout {
    pub(super) spots: Vec<Spot>,
    pub(super) lists: Vec<List>,
}

/// A list of an event.
pub(super) struct List {
    /// The field of an item of it, as `/data/outputs/*`.
    pub(super) field: String,
    /// Where each item stands.
    pub(super) items: Vec<Range<usize>>,
}

/// What is open at a place of a text.
enum Open {
    /// An object, with the name of the member under way, and whether that name was read.
    Object { member: String, named: bool },
    /// A list by its number, and where its item under way begins.
    List { list: usize, from: usize },
}

impl Layout {
    /// The layout of `text`, or `None` where it is no JSON.
    pub(super) fn of(text: &[u8]) -> Option<Self> {
        let mut layout = Self {
            spots: Vec::new(),
            lists: Vec::new(),
        };
        let mut open = Vec::new();
        let mut read = 0;
        for token in tokens(text)? {
            let at = whole(text, &token);
            layout.marks(text, read..at.start, &mut open);
            read = at.end;
            let mut name = false;
            if let Some(Open::Object { member, named }) = open.last_mut()
                && !*named
            {
                *member = String::from_utf8_lossy(&text[token.at.clone()]).into_owned();
                name = true;
            }
            let mut field = field_of(&open);
            if name {
                field.push('#');
            }
            let item = open.iter().rev().find_map(|open| match open {
                Open::List { list, .. } => Some((*list, layout.lists[*list].items.len())),
                Open::Object { .. } => None,
            });
            layout.spots.push(Spot { token, field, item });
        }
        layout.marks(text, read..text.len(), &mut open);
        Some(layout)
    }

    /// The strings and the scalars of each list, by its number: those of which it is the innermost.
    pub(super) fn of_lists(&self) -> BTreeMap<usize, Vec<usize>> {
        let mut lists: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (at, spot) in self.spots.iter().enumerate() {
            if let Some((list, _)) = spot.item {
                lists.entry(list).or_default().push(at);
            }
        }
        lists
    }

    /// The item of `list` that `spot` stands in, and the member of the item, as `/name`.
    pub(super) fn member<'a>(&self, spot: &'a Spot, list: usize) -> Option<(usize, &'a str)> {
        let (_, item) = spot.item.filter(|(of, _)| *of == list)?;
        Some((
            item,
            spot.field.strip_prefix(self.lists[list].field.as_str())?,
        ))
    }

    /// Reads the marks of JSON in `part` of the text, which holds no string and no scalar.
    fn marks(&mut self, text: &[u8], part: Range<usize>, open: &mut Vec<Open>) {
        for at in part {
            match text[at] {
                b'{' => open.push(Open::Object {
                    member: String::new(),
                    named: false,
                }),
                b'[' => {
                    open.push(Open::List {
                        list: self.lists.len(),
                        from: at + 1,
                    });
                    self.lists.push(List {
                        field: field_of(open),
                        items: Vec::new(),
                    });
                }
                b':' => {
                    if let Some(Open::Object { named, .. }) = open.last_mut() {
                        *named = true;
                    }
                }
                b',' => match open.last_mut() {
                    Some(Open::Object { named, .. }) => *named = false,
                    Some(Open::List { list, from }) => {
                        self.lists[*list].items.push(*from..at);
                        *from = at + 1;
                    }
                    None => {}
                },
                b'}' | b']' => {
                    if let Some(Open::List { list, from }) = open.pop()
                        && !text[from..at].trim_ascii().is_empty()
                    {
                        self.lists[list].items.push(from..at);
                    }
                }
                _ => {}
            }
        }
    }
}

/// The field of what stands inside all of `open`.
fn field_of(open: &[Open]) -> String {
    let mut field = String::new();
    for open in open {
        field.push('/');
        match open {
            Open::Object { member, .. } => field.push_str(member),
            Open::List { .. } => field.push('*'),
        }
    }
    field
}
