use super::*;

#[test]
fn a_home_without_the_file_rotates_nothing_by_itself() {
    let (settings, unread) = Settings::of_home(None);
    assert_eq!((settings, unread), (Settings::default(), None));
    assert_eq!(Settings::read(""), Ok(Settings::default()));
    assert!(!settings.on);
    assert_eq!(settings.large, 100_000);
    assert_eq!(settings.context.parts(), 600_000);
}

/// The file of the module's page reads.
#[test]
fn the_file_reads_as_it_is_shown() {
    let shown = include_str!("../settings.rs")
        .split("//! ```toml\n")
        .nth(1)
        .and_then(|shown| shown.split("//! ```").next())
        .expect("the module shows a file")
        .lines()
        .map(|line| line.trim_start_matches("//!"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        Settings::read(&shown),
        Ok(Settings {
            on: true,
            ..Settings::default()
        })
    );
    assert_eq!(
        Settings::read("large = 1\n[policy]\ncontext = \"100%\""),
        Ok(Settings {
            large: 1,
            on: false,
            context: Share::WHOLE,
        })
    );
    let least = Settings::read("large = 50000\n[policy]\non = true");
    assert_eq!(least.map(|settings| settings.large), Ok(LEAST));
}

/// A file that does not read leaves policy off, and says what is wrong with it.
#[test]
fn a_file_that_does_not_read_switches_nothing_on() {
    for (text, says) in [
        ("large = 0\n[policy]\non = true", "0 tokens"),
        ("large = 49999\n[policy]\non = true", "50000 is the least"),
        ("[policy]\non = true\ncontext = \"0%\"", "\"0%\""),
        ("[policy]\non = true\ncontext = \"101%\"", "\"101%\""),
        ("[policy]\non = true\ncontext = \"60\"", "\"60\""),
        ("[policy]\non = true\ncontext = \"+60%\"", "\"+60%\""),
        ("[policy]\non = true\ncontext = \"%\"", "\"%\""),
        ("[policy]\non = true\nshare = \"60%\"", "does not read"),
        ("on = true", "does not read"),
        ("[policy", "does not read"),
    ] {
        let (settings, unread) = Settings::of_home(Some(text));
        assert_eq!(settings, Settings::default(), "{text}");
        let unread = unread
            .unwrap_or_else(|| panic!("the text reads: {text}"))
            .to_string();
        assert!(unread.contains(says), "{text}: {unread}");
        assert!(unread.ends_with("No session rotates by policy until it reads"));
    }
}
