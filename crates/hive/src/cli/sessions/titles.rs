//! The titles of the sessions of a list: what the harness calls a session, in its transcript.
//!
//! A title is words of the session. So it stands in quotes on a line of its own under the row, never in
//! a column, and as text alone, as the lines of `hive transcript` do: a control character, an escape of
//! a terminal, a mark of direction and a hidden character stand as their escapes, and the end of a line
//! as a blank.
//!
//! The list does without them. Where the daemon does not serve them, refuses them, as it does to a
//! process of a session, or gives no answer, the list has none, and nothing is said of it.

use hive_api::contract::query::TitlesQuery;
use hive_api::contract::resource::Resource;
use hive_api::contract::transcripts::TitlePage;
use hive_api::contract::views::SessionView;
use hive_core::id::SessionId;

use super::Look;
use crate::cli::out::text::{WIDTH, cut, printable, width_of};

/// The titles of `sessions` that the daemon gives, asked for [`TitlesQuery::MOST`] at a time.
pub fn of(look: &Look<'_>, sessions: &[SessionView]) -> Vec<(SessionId, String)> {
    let mut titles = Vec::new();
    if !look.serves(Resource::Titles) {
        return titles;
    }
    for some in sessions.chunks(TitlesQuery::MOST) {
        let ids: Vec<String> = some
            .iter()
            .map(|view| view.session.id.to_string())
            .collect();
        // Where one answer does not come, no other is waited for.
        let Ok(page) =
            look.get::<TitlePage>("titles.list", "/v1/titles", &[("session", ids.join(","))])
        else {
            break;
        };
        let given = page.typed.items.into_iter();
        titles.extend(given.map(|one| (one.session, one.title.text)));
    }
    titles
}

/// `text`, the list of `sessions`, with each of `titles` under the row of its session, from the column
/// of the id on and within [`WIDTH`] columns.
pub fn under(text: &str, sessions: &[SessionView], titles: &[(SessionId, String)]) -> String {
    let Some(id) = text.lines().next().and_then(|head| head.find("id")) else {
        return text.to_owned();
    };
    let mut out = String::with_capacity(text.len());
    for (at, line) in text.lines().enumerate() {
        out.push_str(line);
        out.push('\n');
        let title = at
            .checked_sub(1)
            .and_then(|row| sessions.get(row))
            .and_then(|view| titles.iter().find(|(of, _)| *of == view.session.id))
            .map(|(_, title)| quoted(title, WIDTH - id));
        if let Some(title) = title {
            out.push_str(&format!("{:id$}{title}\n", ""));
        }
    }
    out
}

/// `title` in quotes, as text on one line within `most` columns.
fn quoted(title: &str, most: usize) -> String {
    let words = title
        .split(['\n', '\r', '\t'])
        .filter(|words| !words.is_empty());
    let words = words.collect::<Vec<_>>().join(" ");
    let words = printable(words.trim());
    format!("\"{}\"", cut(&words, most.saturating_sub(width_of("\"\""))))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::cli::code::Code;
    use crate::cli::look::fake::{self, Fake, ran};

    /// The id of the session `n`, which its last characters tell from the others.
    fn id_of(n: usize) -> String {
        format!("5d20f6a1-8f9b-7000-8203-0405{:08x}", 0xa000_0000 + n)
    }

    /// A daemon that holds `count` sessions, and answers each question for titles with `titles`.
    fn holding(count: usize, titles: &[(usize, &str)]) -> Fake {
        let views = (0..count).map(|n| {
            let mut view = fake::session(1, (12, 701), "running", None, None);
            view["session"]["id"] = json!(id_of(n));
            view
        });
        let given = titles.iter().map(|(n, text)| {
            let title = json!({"text": text, "bytes": text.len(), "cut": false, "masked": 0});
            json!({"session": id_of(*n), "title": title, "by": "harness"})
        });
        let mut page = json!({"at": fake::AT});
        page["items"] = given.collect();
        Fake::new()
            .with("/v1/sessions", fake::page(views.collect()))
            .refusing("/v1/runs/", 404, "not_found")
            .with("/v1/nodes", fake::page(json!([])))
            .with("/v1/titles", page)
    }

    /// The list that `api` gives, and that the command said nothing beside it.
    fn listed(api: &Fake) -> String {
        let (code, text, errors) = ran(api, &["sessions"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        text
    }

    /// How many sessions each question for titles named.
    fn asked(api: &Fake) -> Vec<usize> {
        let asked = api.asked();
        let ids = asked
            .iter()
            .filter_map(|target| target.strip_prefix("/v1/titles?session="));
        ids.map(|ids| ids.split(',').count()).collect()
    }

    #[test]
    fn a_title_stands_in_quotes_under_the_row_of_its_session_and_the_rows_stay() {
        let plain = listed(&holding(3, &[]));
        let api = holding(3, &[(2, "Mend the gate"), (0, "Count the barns")]);
        let text = listed(&api);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 6, "{text}");
        assert_eq!(lines[2], "    \"Count the barns\"");
        assert_eq!(lines[5], "    \"Mend the gate\"");
        let rows: Vec<&str> = [0, 1, 3, 4].map(|at| lines[at]).to_vec();
        assert_eq!(rows, plain.lines().collect::<Vec<_>>());
        assert_eq!(lines[1].find("a0000000"), Some(4), "{text}");
        assert_eq!(asked(&api), [3]);
    }

    #[test]
    fn a_title_is_text_on_one_line_within_the_width_of_the_list() {
        let long = "plank ".repeat(170);
        let api = holding(
            2,
            &[(0, "\u{1b}[31mMend\u{202e}\r\nthe\tgate\n"), (1, &long)],
        );
        let text = listed(&api);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 5, "{text}");
        assert_eq!(lines[2], "    \"\\u{1b}[31mMend\\u{202e} the gate\"");
        assert_eq!(width_of(lines[4]), WIDTH, "{text}");
        assert!(lines[4].starts_with("    \"plank plank "), "{text}");
        assert!(lines[4].ends_with('"'), "{text}");
    }

    #[test]
    fn the_titles_of_a_long_list_are_asked_for_a_hundred_at_a_time() {
        let api = holding(201, &[(0, "Count the barns"), (200, "Mend the gate")]);
        let text = listed(&api);
        assert_eq!(asked(&api), [100, 100, 1]);
        assert_eq!(text.lines().count(), 1 + 201 + 2, "{text}");
        assert!(text.ends_with("\n      \"Mend the gate\"\n"), "{text}");
    }

    #[test]
    fn the_list_comes_without_titles_where_the_daemon_gives_none() {
        let plain = listed(&holding(101, &[]));
        // A process of a session is refused, and one refusal is enough.
        let api = holding(101, &[(0, "Count the barns")]);
        let api = api.refusing("/v1/titles", 403, "token_needed");
        assert_eq!(listed(&api), plain);
        assert_eq!(asked(&api), [100]);
        // An earlier daemon does not know the resource, and is not asked.
        let mut earlier: Value = fake::installation("UTC");
        let serves = earlier["serves"].as_array_mut().expect("the resources");
        serves.retain(|name| name != "titles");
        let api = holding(101, &[(0, "Count the barns")]).with("/v1/installation", earlier);
        assert_eq!(listed(&api), plain);
        assert_eq!(asked(&api), [0; 0]);
    }

    #[test]
    fn the_page_as_json_asks_for_no_title() {
        let api = holding(2, &[(0, "Count the barns")]);
        let (code, text, _) = ran(&api, &["sessions", "--json"]);
        assert_eq!(code, Code::Done);
        assert!(!text.contains("Count the barns"), "{text}");
        assert_eq!(asked(&api), [0; 0]);
    }
}
