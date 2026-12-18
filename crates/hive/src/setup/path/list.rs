//! The list of folders of Windows' `Path` value: pure functions of text to text.
//!
//! Entries are split at `;`, and an empty entry is kept where it stands. Two entries name one
//! folder where they are equal without case, without a closing `\` or `/`, without the double
//! quotes that may stand around an entry, and with the variables of the value (`%USERPROFILE%`)
//! expanded by the function given. `remove(add(value))` is the value for every value that does
//! not name the folder already, and a property test holds it.

/// The value with `folder` added at its end, or `None` where an entry names it already. A value
/// that is missing or empty becomes the folder alone.
pub fn add(value: Option<&str>, folder: &str, expand: &dyn Fn(&str) -> String) -> Option<String> {
    match value {
        Some(value) if names(value, folder, expand) => None,
        Some(value) if !value.is_empty() => Some(format!("{value};{folder}")),
        _ => Some(folder.to_owned()),
    }
}

/// The value without every entry that names `folder`, and without the `;` that `add` put before it.
pub fn remove(value: &str, folder: &str, expand: &dyn Fn(&str) -> String) -> String {
    let kept: Vec<&str> = value
        .split(';')
        .filter(|entry| !same(entry, folder, expand))
        .collect();
    kept.join(";")
}

/// Whether an entry of the value names `folder`.
pub fn names(value: &str, folder: &str, expand: &dyn Fn(&str) -> String) -> bool {
    value.split(';').any(|entry| same(entry, folder, expand))
}

/// Whether an entry names `folder` (the module doc).
fn same(entry: &str, folder: &str, expand: &dyn Fn(&str) -> String) -> bool {
    !entry.is_empty() && plain(&expand(entry)) == plain(folder)
}

/// A folder as it is compared: without its quotes, a closing `\` or `/`, and case.
fn plain(folder: &str) -> String {
    let folder = folder.trim();
    let folder = folder
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(folder);
    folder.trim_end_matches(['\\', '/']).to_lowercase()
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::config;
    use proptest::prelude::*;

    use super::*;

    /// The folder of the binary of the tests.
    const FOLDER: &str = r"C:\Users\someone\AppData\Local\Programs\Hive\bin";

    /// An expansion that knows one variable.
    fn expand(text: &str) -> String {
        text.replace("%LOCALAPPDATA%", r"C:\Users\someone\AppData\Local")
    }

    /// A value of `Path`: entries of folders, empty ones among them, that never name [`FOLDER`].
    fn value() -> impl Strategy<Value = String> {
        let entry = prop_oneof![
            Just(String::new()),
            r"[A-Z]:\\[a-z ]{1,8}(\\[a-z]{1,6}){0,2}\\?",
            Just(r"%LOCALAPPDATA%\Programs\Other".to_owned()),
        ];
        proptest::collection::vec(entry, 0..6).prop_map(|entries| entries.join(";"))
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn remove_undoes_add(value in value()) {
            prop_assume!(!names(&value, FOLDER, &expand));
            let added = add(Some(&value), FOLDER, &expand).expect("the folder is added");
            prop_assert!(names(&added, FOLDER, &expand));
            prop_assert_eq!(add(Some(&added), FOLDER, &expand), None);
            prop_assert_eq!(remove(&added, FOLDER, &expand), value);
        }
    }

    #[test]
    fn a_missing_value_becomes_the_folder() {
        assert_eq!(add(None, FOLDER, &expand).as_deref(), Some(FOLDER));
        assert_eq!(add(Some(""), FOLDER, &expand).as_deref(), Some(FOLDER));
        assert_eq!(remove(FOLDER, FOLDER, &expand), "");
    }

    #[test]
    fn an_entry_is_found_without_case_and_closing_backslash() {
        let value = r"C:\Windows;c:\users\SOMEONE\appdata\local\programs\hive\BIN\;D:\tools";
        assert!(names(value, FOLDER, &expand));
        assert_eq!(add(Some(value), FOLDER, &expand), None);
        assert_eq!(remove(value, FOLDER, &expand), r"C:\Windows;D:\tools");
        let quoted = format!("C:\\Windows;\"{FOLDER}\"");
        assert!(
            names(&quoted, FOLDER, &expand),
            "an entry in quotes names it"
        );
        assert!(!names(
            r"C:\Windows;C:\Users\someone\AppData\Local\Programs\Hive",
            FOLDER,
            &expand
        ));
    }

    #[test]
    fn an_expanded_entry_is_found() {
        let value = r"%LOCALAPPDATA%\Programs\Hive\bin;C:\Windows";
        assert!(names(value, FOLDER, &expand));
        assert_eq!(remove(value, FOLDER, &expand), r"C:\Windows");
        assert!(
            !names(value, FOLDER, &|text: &str| text.to_owned()),
            "unexpanded, it is another folder"
        );
    }

    #[test]
    fn empty_entries_are_kept() {
        let value = r"C:\Windows;;D:\tools;";
        let added = add(Some(value), FOLDER, &expand).expect("it is added");
        assert_eq!(added, format!(r"C:\Windows;;D:\tools;;{FOLDER}"));
        assert_eq!(remove(&added, FOLDER, &expand), value);
        let between = format!(r"C:\Windows;;{FOLDER};;D:\tools");
        assert_eq!(remove(&between, FOLDER, &expand), r"C:\Windows;;;D:\tools");
    }
}
