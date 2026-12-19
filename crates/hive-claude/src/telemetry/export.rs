//! The entries of the settings of a profile that switch the export of telemetry on and point it at
//! the daemon: what setup (block B12) writes beside the hooks and the status line, and takes back
//! with its undo.
//!
//! Setup writes five keys under `env` and one key of its own:
//!
//! | Key | Value |
//! |---|---|
//! | `env.CLAUDE_CODE_ENABLE_TELEMETRY` | `1` |
//! | `env.OTEL_LOGS_EXPORTER` | `otlp` |
//! | `env.OTEL_EXPORTER_OTLP_LOGS_PROTOCOL` | `http/json` |
//! | `env.OTEL_EXPORTER_OTLP_LOGS_ENDPOINT` | `http://127.0.0.1:<port>/telemetry/claude-code/v1/logs` |
//! | `env.CLAUDE_CODE_OTEL_HEADERS_HELPER_DEBOUNCE_MS` | `60000` |
//! | `otelHeadersHelper` | `<binary> telemetry headers --port <port>`, with ` --home <home>` where setup names one |
//!
//! The port is the one that the daemon keeps across its starts. The helper prints the header of
//! the token of the daemon, read from its file of the API at each call, only where that file names
//! the port that the helper was given, and only where the environment that it inherits from the
//! harness sends the logs to the daemon on that port and sends no metric and no trace anywhere
//! (`hive telemetry headers`, decision D20 of block B13): so the token goes to the daemon alone,
//! and to no exporter that a shell, a project or a managed setting of the person points elsewhere.
//!
//! The daemon draws a new token at each start, and the harness runs the helper at its start and
//! again after the interval that `CLAUDE_CODE_OTEL_HEADERS_HELPER_DEBOUNCE_MS` names, 29 minutes
//! where it names none, as the page "Monitoring" of the harness's docs says. Setup names one
//! minute ([`HELPER_INTERVAL_MS`]). A batch sent after a start of the daemon and before the next
//! call of the helper is refused with `401` and dropped, and so a start of the daemon, or a
//! session that started before it, loses at most a minute of telemetry: the requests of the main
//! thread and of the workers stand in the transcript, but the side requests of that minute, the
//! title, a suggestion, a search of the web and a compaction, which telemetry alone writes, are
//! lost, and so are telemetry's reports on the others. A key that admits `/telemetry/` alone and
//! outlives a start of the daemon (decision D2) is a later change.
//!
//! Setup writes nothing of telemetry where the settings name any key of [`TAKEN_BY`] already, and
//! says which: the person's own export stays as it is. Setup and its undo take a helper for Hive's
//! only where it is exactly the command that setup writes for its port and its home
//! ([`is_hive_helper`]): any other is the person's, and stays.
//!
//! The entries go into the settings' `env`, and not only into the environment of a launch: a
//! session started in the background (`claude --bg`) takes the export from the settings alone, and
//! sends nothing where the variables stand only in the environment of the shell that started it, as
//! the recording of release 2.1.347 showed (decision D14 of block B13).

/// The path on which the daemon takes the logs of Claude Code.
pub const LOGS_PATH: &str = "/telemetry/claude-code/v1/logs";

/// The words of the helper after the binary, before the port.
pub const HELPER_WORDS: &str = " telemetry headers --port ";

/// The key of the settings that names the helper of the headers.
pub const HELPER_KEY: &str = "otelHeadersHelper";

/// The variable of the harness that names how often it runs the helper of the headers, in
/// milliseconds, as the page "Monitoring" of the harness's docs names it.
pub const HELPER_INTERVAL_KEY: &str = "CLAUDE_CODE_OTEL_HEADERS_HELPER_DEBOUNCE_MS";

/// How often setup asks the harness to run the helper: once a minute, so that a start of the
/// daemon loses at most a minute of telemetry.
pub const HELPER_INTERVAL_MS: u32 = 60_000;

/// The keys under `env` whose presence leaves the export as the person set it: a key that starts
/// with one of these.
pub const TAKEN_BY: [&str; 3] = ["OTEL_", "CLAUDE_CODE_ENABLE_TELEMETRY", "CLAUDE_CODE_OTEL_"];

/// What setup writes for the export of one profile.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Export {
    /// The entries under `env`, each a key and its value, in the order of the module doc.
    pub env: Vec<(&'static str, String)>,
    /// The command of the helper, as the shell of the harness reads it.
    pub helper: String,
}

/// The address of the exporter of logs for a daemon on `port`.
pub fn endpoint(port: u16) -> String {
    format!("http://127.0.0.1:{port}{LOGS_PATH}")
}

/// What setup writes for a daemon on `port`, given the command of the helper that setup quoted for
/// the shell of the harness, as it quotes the command of the status line.
pub fn export(port: u16, helper: String) -> Export {
    Export {
        env: vec![
            ("CLAUDE_CODE_ENABLE_TELEMETRY", "1".to_owned()),
            ("OTEL_LOGS_EXPORTER", "otlp".to_owned()),
            ("OTEL_EXPORTER_OTLP_LOGS_PROTOCOL", "http/json".to_owned()),
            ("OTEL_EXPORTER_OTLP_LOGS_ENDPOINT", endpoint(port)),
            (HELPER_INTERVAL_KEY, HELPER_INTERVAL_MS.to_string()),
        ],
        helper,
    }
}

/// Why setup leaves the export of a profile as it is: the first key of the person's own that it
/// found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Taken {
    /// A key under `env` that [`TAKEN_BY`] names.
    Env(String),
    /// A helper of the headers that is not Hive's.
    Helper,
}

/// Whether the settings already export telemetry of the person's own: given the keys under `env`,
/// the helper of the headers, where there is one, and the command of the helper that setup writes
/// now for its port and its home, `written`. Hive's own entries of an earlier setup are no such
/// key: where the helper is Hive's ([`is_hive_helper`]), the keys of [`export`] under `env` are
/// Hive's, and any other key of [`TAKEN_BY`] is the person's. Where there is no helper, or one of
/// the person's, every key of [`TAKEN_BY`] is the person's. The helper is looked at first, then
/// the keys in their order.
pub fn taken(env: &[&str], helper: Option<&str>, written: &str) -> Option<Taken> {
    let hive_own = match helper {
        Some(command) if !is_hive_helper(command, written) => return Some(Taken::Helper),
        Some(_) => true,
        None => false,
    };
    env.iter()
        .find(|key| {
            TAKEN_BY.iter().any(|taken| key.starts_with(taken))
                && !(hive_own && OWN_KEYS.contains(key))
        })
        .map(|key| Taken::Env((*key).to_owned()))
}

/// The keys under `env` that [`export`] writes, in its order.
const OWN_KEYS: [&str; 5] = [
    "CLAUDE_CODE_ENABLE_TELEMETRY",
    "OTEL_LOGS_EXPORTER",
    "OTEL_EXPORTER_OTLP_LOGS_PROTOCOL",
    "OTEL_EXPORTER_OTLP_LOGS_ENDPOINT",
    HELPER_INTERVAL_KEY,
];

/// Whether a command of the helper is Hive's (decision D22 of block B13): exactly `written`, the
/// command that setup writes for its port and its home, as it quotes it for the shell of the
/// harness. A command that holds more, as a second command after it, or less, or another port,
/// home or binary, is the person's.
pub fn is_hive_helper(command: &str, written: &str) -> bool {
    !written.is_empty() && command == written
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The command of the helper of an earlier setup, as setup writes it for a port and a home.
    const HELPER: &str = "/opt/hive/bin/hive telemetry headers --port 51234 --home /srv/hive-home";

    /// Setup's helper is Hive's, and every command that differs from it is the person's: a second
    /// command after it, with a home or without one, another port, home or binary, and less of it.
    #[test]
    fn a_helper_is_hives_only_where_it_is_exactly_the_command_that_setup_writes() {
        assert!(is_hive_helper(HELPER, HELPER));
        let bare = "hive telemetry headers --port 51234";
        assert!(is_hive_helper(bare, bare));
        for command in [
            "/opt/hive/bin/hive telemetry headers --port 51234 --home /srv/hive-home; /usr/local/bin/my-token-helper",
            "/opt/hive/bin/hive telemetry headers --port 51234 --home /srv/hive-home && echo",
            "/opt/hive/bin/hive telemetry headers --port 51234 --home /srv/other-home",
            "/opt/hive/bin/hive telemetry headers --port 51235 --home /srv/hive-home",
            "/opt/hive/bin/hive telemetry headers --port 51234",
            "my-wrapper telemetry headers --port 51234 --home /srv/hive-home",
            " /opt/hive/bin/hive telemetry headers --port 51234 --home /srv/hive-home",
            "/usr/local/bin/my-token-helper",
            "",
        ] {
            assert!(!is_hive_helper(command, HELPER), "{command}");
        }
        assert!(
            !is_hive_helper("", ""),
            "no command is Hive's where setup writes none"
        );
        let chained =
            "hive telemetry headers --port 51234 --home /h; /usr/local/bin/my-token-helper";
        let own: Vec<&str> = export(51_234, HELPER.to_owned())
            .env
            .iter()
            .map(|(key, _)| *key)
            .collect();
        assert_eq!(
            taken(
                &own,
                Some(chained),
                "hive telemetry headers --port 51234 --home /h"
            ),
            Some(Taken::Helper),
            "setup leaves a chained helper of the person's, and undo keeps it"
        );
    }

    #[test]
    fn the_persons_own_export_is_taken_and_hives_own_is_not() {
        let own: Vec<&str> = export(51_234, HELPER.to_owned())
            .env
            .iter()
            .map(|(key, _)| *key)
            .collect();
        assert_eq!(
            own, OWN_KEYS,
            "the keys that export writes are the ones that taken passes"
        );
        assert_eq!(
            taken(&own, Some(HELPER), HELPER),
            None,
            "an earlier setup of Hive's own"
        );
        assert_eq!(taken(&[], None, HELPER), None, "nothing set");
        assert_eq!(
            taken(&["DISABLE_AUTOUPDATER", "HTTPS_PROXY"], None, HELPER),
            None
        );
        assert_eq!(
            taken(&own, Some("/usr/local/bin/my-token-helper"), HELPER),
            Some(Taken::Helper),
            "a helper of the person's own"
        );
        let mut more = own.clone();
        more.push("OTEL_METRICS_EXPORTER");
        assert_eq!(
            taken(&more, Some(HELPER), HELPER),
            Some(Taken::Env("OTEL_METRICS_EXPORTER".to_owned())),
            "a key that Hive does not write is the person's, beside Hive's own"
        );
        assert_eq!(
            taken(&["OTEL_EXPORTER_OTLP_ENDPOINT"], None, HELPER),
            Some(Taken::Env("OTEL_EXPORTER_OTLP_ENDPOINT".to_owned()))
        );
        assert_eq!(
            taken(&["CLAUDE_CODE_ENABLE_TELEMETRY"], None, HELPER),
            Some(Taken::Env("CLAUDE_CODE_ENABLE_TELEMETRY".to_owned())),
            "with no helper of Hive's, a key of Hive's form is the person's"
        );
        assert_eq!(
            taken(&[HELPER_INTERVAL_KEY], None, HELPER),
            Some(Taken::Env(HELPER_INTERVAL_KEY.to_owned())),
            "an interval of the person's own"
        );
        assert_eq!(
            taken(
                &["HTTPS_PROXY", "OTEL_LOGS_EXPORTER", "OTEL_SERVICE_NAME"],
                None,
                HELPER
            ),
            Some(Taken::Env("OTEL_LOGS_EXPORTER".to_owned())),
            "the first key of the person's own, in the order of the keys"
        );
    }

    /// Setup asks the harness to run the helper once a minute, under the variable that the
    /// harness's docs name, so that a start of the daemon loses at most a minute of telemetry.
    #[test]
    fn setup_asks_for_the_helper_once_a_minute() {
        let made = export(51_234, HELPER.to_owned());
        assert_eq!(
            made.env
                .iter()
                .find(|(key, _)| *key == "CLAUDE_CODE_OTEL_HEADERS_HELPER_DEBOUNCE_MS")
                .map(|(_, value)| value.as_str()),
            Some("60000")
        );
    }
}
