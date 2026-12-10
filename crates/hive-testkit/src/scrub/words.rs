//! The invented words and names of the kit.
//!
//! Every name, text, key and part of a path that the scrubber writes is one of these. So the check
//! of the fixtures knows what a scrubbed fixture may hold, and needs no list of real names to know
//! what it may not (its rule `words`). A scenario is written by hand and a golden log from what a
//! test plays, and they name what they play, as a project `billing`: these lists do not hold
//! them, and the other rules of the check do.
//!
//! A list is handed out in its order, and once it runs out the same entries come again with a
//! count, `-2`, `-3` and so on, so that two values that the scrubber keeps apart never share a
//! name or a word.

use super::Sort;

/// The invented owner of every home folder.
pub const OWNER: &str = "dev";

/// The invented home folder, on each of the three systems.
pub const HOMES: &[&str] = &["/home/dev", "/Users/dev", "C:\\Users\\dev"];

/// The invented names of one sort, in the order that the scrubber hands them out.
pub fn names(sort: Sort) -> &'static [&'static str] {
    match sort {
        Sort::Person => &["dev", "reviewer", "operator"],
        Sort::Node => &["laptop", "w1", "w2", "w3", "ci"],
        Sort::Project => &["shop-backend", "media", "books", "tools"],
        Sort::Account => &["A", "B", "C"],
    }
}

/// The invented words that a replaced text is made of.
pub const WORDS: &[&str] = &[
    "alder", "birch", "cedar", "dune", "ember", "fern", "grove", "heath", "inlet", "juniper",
    "kelp", "larch", "moss", "nettle", "oak", "pine", "quartz", "reed", "sedge", "thorn",
];

/// The name of a sort that the scrubber hands out for the count `n`, from 0.
pub fn name(sort: Sort, n: u64) -> String {
    nth(names(sort), n)
}

/// Whether a text is a name of this sort that the kit invents.
pub fn is_name(sort: Sort, text: &str) -> bool {
    is_of(names(sort), text)
}

/// The word that the scrubber hands out for the count `n`, from 0, where a value needs a word of
/// its own, as a part of a path does.
pub fn word(n: u64) -> String {
    nth(WORDS, n)
}

/// Whether a text is a word that the kit invents.
pub fn is_word(text: &str) -> bool {
    is_of(WORDS, text)
}

/// Whether a text is a word or a name of any sort that the kit invents.
pub fn is_invented(text: &str) -> bool {
    is_word(text)
        || [Sort::Person, Sort::Node, Sort::Project, Sort::Account]
            .into_iter()
            .any(|sort| is_name(sort, text))
}

/// The entry of a list for the count `n`: the entries in their order, then again with a count.
fn nth(list: &[&str], n: u64) -> String {
    let length = list.len() as u64;
    // The lists are not empty, and the index is below their length.
    let entry = list[(n % length) as usize];
    match n / length {
        0 => entry.to_owned(),
        round => format!("{entry}-{}", round + 1),
    }
}

/// Whether a text is an entry of the list, with or without the count of a later round.
fn is_of(list: &[&str], text: &str) -> bool {
    list.iter().any(|entry| {
        text == *entry
            || text
                .strip_prefix(entry)
                .and_then(|rest| rest.strip_prefix('-'))
                .is_some_and(|count| {
                    !count.starts_with('0') && count.parse::<u64>().is_ok_and(|count| count >= 2)
                })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names and the words are handed out in their order, never twice, and each is known for
    /// one of the kit's own.
    #[test]
    fn every_name_and_word_handed_out_is_known_and_none_twice() {
        for sort in [Sort::Person, Sort::Node, Sort::Project, Sort::Account] {
            let given: Vec<String> = (0..40).map(|n| name(sort, n)).collect();
            assert_eq!(
                given[0],
                names(sort)[0],
                "the first name of {sort:?} is its first"
            );
            for (n, one) in given.iter().enumerate() {
                assert!(
                    is_name(sort, one),
                    "the name {one} of {sort:?} is not known as the kit's"
                );
                assert!(
                    !given[..n].contains(one),
                    "the name {one} of {sort:?} was handed out twice"
                );
            }
        }
        let words: Vec<String> = (0..70).map(word).collect();
        assert_eq!(
            words[20], "alder-2",
            "after the list, the words come again with a count"
        );
        for (n, one) in words.iter().enumerate() {
            assert!(is_word(one), "the word {one} is not known as the kit's");
            assert!(
                !words[..n].contains(one),
                "the word {one} was handed out twice"
            );
        }
        for stranger in [
            "", "alder-", "alder-1", "alder-02", "alders", "Alder", "dev-0",
        ] {
            assert!(
                !is_word(stranger) && !is_name(Sort::Person, stranger),
                "{stranger:?} is taken for an invented word or name"
            );
        }
    }
}
