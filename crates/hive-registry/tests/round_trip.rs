//! Load, write back and load again (layer `property`): for each kind of B11, the fields read
//! from a file, written back with `format::write` from their JSON and read again, are the same
//! fields, and make the same definition.
//!
//! The strategies make the fields of each kind from the strategies of `hive-core`
//! (`hive_core::strategy::config()` for the number of cases): names, tiers, handles, tool
//! classes, money. They also make texts with keys that need quotes and every escape, and YAML
//! texts that look like other scalars (`no`, `1.0`, `~`), which a quoted writer keeps as text.
//!
//! Two properties hold the readers themselves, for every kind: no text makes a reader panic, and
//! a JSON value written in a format reads back as itself.

use std::collections::BTreeMap;
use std::path::PathBuf;

use hive_core::account::{AccountKind, AccountName, ProviderName, Tag};
use hive_core::id::{AccountId, ProjectId};
use hive_core::name::{
    HarnessName, LandscapeName, ProjectName, RoleName, RuleName, SwarmName, TemplateName,
    WorkflowName,
};
use hive_core::plan::ConnectorName;
use hive_core::strategy::{dial, every, folder, handle, id, name, name_text};
use hive_registry::file::{FilePath, Root};
use hive_registry::format::{self, Format};
use hive_registry::kind::{FileOf, Kind};
use hive_registry::kinds::accounts::{
    self, AccountEntry, AccountsFile, AccountsKind, BetweenSubscriptions, ProfileEntry,
    ProviderUse, Strategy as Chosen, WhenAllUsed,
};
use hive_registry::kinds::prices::{
    ModelEntry, NeutralSettings, PriceEntry, PricesFile, PricesKind, UseEntry,
};
use hive_registry::kinds::project::{
    Defaults, Limits, ProjectFile, ProjectKind, Tracker, TrackerKind, WorkspaceEntry,
};
use hive_registry::kinds::role::{HostingWord, RoleFile, RoleKind};
use hive_registry::kinds::router::{
    DefaultEntry, DialEntry, MatchEntry, RouterFile, RouterKind, RuleEntry,
};
use hive_registry::place::Places;
use hive_registry::problem::{Code, Problem};
use hive_registry::registry::Origin;
use hive_registry::value::{Amount, Day, PlainName};
use proptest::prelude::*;
use proptest::test_runner::{TestCaseError, TestRunner};
use serde::Serialize;
use serde_json::{Map, Number, Value};

/// The three formats.
const FORMATS: [Format; 3] = [Format::Toml, Format::Yaml, Format::Markdown];

/// Any text that a scalar may hold: every character, with the ones that look like other scalars
/// of YAML or that need an escape drawn often.
fn text() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<String>(),
        "\\PC{0,12}",
        prop::sample::select(vec![
            "no",
            "yes",
            "true",
            "~",
            "null",
            "1.0",
            "0x1F",
            "1e3",
            "-",
            "---",
            "...",
            "<<",
            "*a",
            "&a",
            "!a",
            "#",
            "a: b",
            "[",
            "{",
            "\"",
            "'",
            "\\",
            "",
            " ",
            "\t",
            "\r\n",
            "\u{7f}",
            "\u{85}",
            "\u{feff}",
            "\u{2028}",
            "é",
            "2026-12-01",
        ])
        .prop_map(str::to_owned),
    ]
}

/// Any JSON value without null, as every kind's fields write themselves: booleans, integers that
/// TOML takes, finite floats, texts, arrays and objects.
fn value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(|number| Value::Number(number.into())),
        any::<f64>().prop_filter_map("a finite float", |float| Number::from_f64(float)
            .map(Value::Number)),
        text().prop_map(Value::String),
    ];
    leaf.prop_recursive(4, 48, 6, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..6).prop_map(Value::Array),
            prop::collection::btree_map(text(), inner, 0..6)
                .prop_map(|entries| Value::Object(entries.into_iter().collect::<Map<_, _>>())),
        ]
    })
}

/// Any JSON object without null.
fn object() -> impl Strategy<Value = Value> {
    prop::collection::btree_map(text(), value(), 0..8)
        .prop_map(|entries| Value::Object(entries.into_iter().collect::<Map<_, _>>()))
}

/// What a kind made of a file: its definition, or the codes of its problems, whose places differ
/// between two layouts of one set of fields.
fn outcome<D>(made: Result<D, Vec<Problem>>) -> Result<D, Vec<Code>> {
    made.map_err(|problems| problems.iter().map(|problem| problem.code).collect())
}

/// Writes the fields of a kind in its format from their JSON, reads them back, and makes a
/// definition: the fields read are the fields written, and they make what the fields make
/// themselves, with no places.
fn holds<K>(
    kind: &K,
    path: &str,
    fields: &K::Fields,
    body: Option<&str>,
) -> Result<(), TestCaseError>
where
    K: Kind,
    K::Fields: Serialize + Clone + PartialEq + core::fmt::Debug,
    K::Definition: PartialEq,
{
    let format = kind.layout().format;
    let value = serde_json::to_value(fields).unwrap();
    let written = format::write(format, &value, body);
    let read = match format::read::<K::Fields>(format, &written) {
        Ok(read) => read,
        Err(unread) => {
            return Err(TestCaseError::fail(format!(
                "the {} file {written:?} did not read back: {unread:?}",
                K::NAME
            )));
        }
    };
    prop_assert_eq!(&read.fields, fields, "the {} file {:?}", K::NAME, written);
    if format == Format::Markdown {
        prop_assert_eq!(read.body.as_deref(), body);
    }
    let origin = Origin::Root(Root::Home(PathBuf::from("home")));
    let path = FilePath::new(path).unwrap();
    let file = |places| FileOf {
        origin: &origin,
        path: &path,
        shown: path.as_str(),
        places,
        body: read.body.as_deref(),
    };
    let none = Places::new();
    prop_assert_eq!(
        outcome(kind.make(read.fields.clone(), &file(&read.places))),
        outcome(kind.make(fields.clone(), &file(&none))),
        "the {} file {:?}",
        K::NAME,
        written
    );
    Ok(())
}

/// Runs a property of a kind over its fields from the configuration of `hive-core`.
fn round_trips<S>(kind: &str, fields: S, property: impl Fn(S::Value) -> Result<(), TestCaseError>)
where
    S: Strategy,
{
    let mut runner = TestRunner::new(hive_core::strategy::config());
    runner.run(&fields, property).unwrap_or_else(|error| {
        panic!("a {kind} file does not round trip through crates/hive-registry/src/kinds/{kind}: {error}")
    });
}

/// A tier as a file writes it: one of the five most of the time, and now and then a word that is
/// none, which the kind refuses alike in either layout.
fn tier_word() -> impl Strategy<Value = String> {
    prop_oneof![
        8 => prop::sample::select(vec!["deep", "standard", "fast", "bulk", "max"]),
        1 => prop::sample::select(vec!["huge", "Deep", "medium"]),
    ]
    .prop_map(str::to_owned)
}

/// A name of the one rule of `hive-core` that has no name type there.
fn plain_name() -> impl Strategy<Value = PlainName> {
    hive_core::strategy::name_text().prop_map(|text| PlainName::try_from(text).unwrap())
}

/// A pattern of paths as a file writes it: one most of the time, and now and then a text that is
/// none.
fn path_text() -> impl Strategy<Value = String> {
    prop_oneof![
        6 => prop::sample::select(vec![
            "crates/**",
            "crates/media/**",
            "docs/*.md",
            "**",
            "agents/**/net/**",
            "src/main.rs",
            "*",
        ])
        .prop_map(str::to_owned),
        1 => prop::sample::select(vec!["../x", "a//b", "c:/x", "a/**b", ""]).prop_map(str::to_owned),
        1 => text(),
    ]
}

/// One rule as a file writes it.
fn rule_entry() -> impl Strategy<Value = RuleEntry> {
    (
        (name::<RuleName>(), any::<bool>()),
        (
            prop::option::of(name::<RoleName>()),
            prop::option::of(plain_name()),
            prop::collection::vec(path_text(), 0..3),
        ),
        (
            tier_word(),
            prop::option::of(name::<HarnessName>()),
            prop::collection::vec(tier_word(), 0..3),
            prop::option::of(text()),
        ),
    )
        .prop_map(
            |((name, pin), (role, kind, paths), (tier, harness, ladder, why))| RuleEntry {
                name,
                pin,
                matches: MatchEntry { role, kind, paths },
                tier,
                harness,
                ladder,
                why,
            },
        )
}

/// The settings of a tier on a harness as a file writes them.
fn dial_entry() -> impl Strategy<Value = DialEntry> {
    (dial(), prop::option::of(dial())).prop_map(|(model, effort)| DialEntry { model, effort })
}

/// An amount of US dollars as a file writes it: a whole number, a decimal or a decimal text.
fn amount() -> impl Strategy<Value = Amount> {
    (0..1_000_000_u64, 0..100_u64, 0..3_u8).prop_map(|(whole, cents, spelling)| match spelling {
        0 => Amount::Whole(whole),
        1 => Amount::Decimal(format!("{whole}.{cents:02}").parse().unwrap()),
        _ => Amount::Text(format!("{whole}.{cents:02}")),
    })
}

/// A text of one of a few spellings most of the time, and now and then any text.
fn one_of(spellings: Vec<&'static str>) -> impl Strategy<Value = String> {
    prop_oneof![
        4 => prop::sample::select(spellings).prop_map(str::to_owned),
        1 => text(),
    ]
}

/// The tracker of a project as a file writes it, with keys that its kind needs or refuses.
fn tracker() -> impl Strategy<Value = Tracker> {
    (
        prop::sample::select(vec![TrackerKind::Github, TrackerKind::Jira]),
        prop::option::of(one_of(vec!["acme/shop", "a-b/c.d", "no-slash"])),
        prop::option::of(one_of(vec!["acme.example"])),
        prop::option::of(one_of(vec!["SHOP"])),
        prop::option::of(text()),
    )
        .prop_map(|(kind, repo, site, project, trigger_label)| Tracker {
            kind,
            repo,
            site,
            project,
            trigger_label,
        })
}

/// What a project's children replace, as a file writes it.
fn defaults() -> impl Strategy<Value = Defaults> {
    (
        (
            prop::option::of(name::<SwarmName>()),
            prop::option::of(name::<HarnessName>()),
            prop::collection::btree_map(name::<RoleName>(), tier_word(), 0..3),
        ),
        (
            prop::collection::vec(name::<RoleName>(), 0..3),
            prop::collection::vec(name::<WorkflowName>(), 0..2),
            prop::collection::vec(name::<TemplateName>(), 0..2),
            prop::collection::vec(name::<ConnectorName>(), 0..2),
            prop::collection::vec(plain_name(), 0..2),
        ),
    )
        .prop_map(
            |((swarm, harness, tiers), (roles, workflows, templates, connectors, skills))| {
                Defaults {
                    swarm,
                    harness,
                    tiers,
                    roles,
                    workflows,
                    templates,
                    connectors,
                    skills,
                }
            },
        )
}

/// What a project's children may only tighten, as a file writes it: accounts by tag, by name and
/// now and then neither, landscapes, handles, patterns of handles and now and then a text that is
/// none, and of each no list or an empty one.
fn limits() -> impl Strategy<Value = Limits> {
    let account = prop_oneof![
        3 => name::<Tag>().prop_map(|tag| format!("tag:{tag}")),
        1 => name::<AccountName>().prop_map(|name| name.to_string()),
        1 => one_of(vec!["tag:", "tag:Work", ""]),
    ];
    let handle = prop_oneof![
        3 => handle().prop_map(|handle| handle.as_str().to_owned()),
        1 => handle().prop_map(|handle| format!("{}/*", handle.as_str())),
        1 => one_of(vec!["vault:*", "vault:a/*/b", "a/b"]),
    ];
    (
        prop::option::of(amount()),
        prop::option::of(amount()),
        prop::option::of(prop::collection::vec(account, 0..3)),
        prop::option::of(prop::collection::vec(name::<LandscapeName>(), 0..2)),
        prop::option::of(prop::collection::vec(handle, 0..3)),
    )
        .prop_map(
            |(budget_per_run_usd, budget_per_day_usd, accounts, landscapes, handles)| Limits {
                budget_per_run_usd,
                budget_per_day_usd,
                accounts,
                landscapes,
                handles,
            },
        )
}

#[test]
fn a_project_file_round_trips() {
    let ids = prop::option::of(prop_oneof![
        6 => id(ProjectId::new).prop_map(|id| id.to_string()),
        1 => text(),
    ]);
    let parents = prop::option::of(one_of(vec!["clients", "clients/acme", "a//b", "Acme"]));
    let workspace = (prop::option::of(name::<LandscapeName>()), folder())
        .prop_map(|(node, path)| WorkspaceEntry { node, path });
    let fields = (
        (
            ids,
            prop::option::of(name::<ProjectName>()),
            parents,
            any::<bool>(),
            prop::collection::vec(name::<Tag>(), 0..4),
        ),
        (
            prop::option::of(tracker()),
            prop::collection::vec(workspace, 0..3),
            defaults(),
            limits(),
        ),
    )
        .prop_map(
            |((id, name, parent, sealed, tags), (tracker, workspaces, defaults, limits))| {
                ProjectFile {
                    id,
                    name,
                    parent,
                    sealed,
                    tags,
                    tracker,
                    workspaces,
                    defaults,
                    limits,
                }
            },
        );
    round_trips("project", fields, |fields| {
        holds(&ProjectKind, "project.toml", &fields, None)
    });
}

#[test]
fn a_router_file_round_trips() {
    let default = (
        prop::option::of(tier_word()),
        prop::option::of(name::<HarnessName>()),
    )
        .prop_map(|(tier, harness)| DefaultEntry { tier, harness });
    let tiers = prop::collection::btree_map(
        name::<HarnessName>(),
        prop::collection::btree_map(tier_word(), dial_entry(), 0..4),
        0..3,
    );
    let fields = (
        prop::collection::vec(rule_entry(), 0..5),
        prop::option::of(default),
        tiers,
    )
        .prop_map(|(rules, default, tiers)| RouterFile {
            rules,
            default,
            tiers,
        });
    round_trips("router", fields, |fields| {
        holds(&RouterKind, "router.toml", &fields, None)
    });
}

#[test]
fn a_role_file_round_trips() {
    let tools = prop::option::of(prop::collection::vec(
        prop::sample::select(vec![
            "read",
            "write",
            "execute",
            "network",
            "browser",
            "delegate",
            "connector:tracker",
            "shell",
        ])
        .prop_map(str::to_owned),
        0..4,
    ));
    let fields = (
        (
            prop::option::of(prop_oneof![
                3 => Just("reviewer".parse::<RoleName>().unwrap()),
                1 => name::<RoleName>(),
            ]),
            prop::option::of(text()),
            prop::option::of(tier_word()),
        ),
        (
            tools,
            prop::collection::vec(plain_name(), 0..3),
            prop::option::of(prop::sample::select(vec![
                HostingWord::InSession,
                HostingWord::OwnSession,
            ])),
        ),
        text(),
    )
        .prop_map(
            |((name, description, tier), (tools, skills, hosting), body)| {
                (
                    RoleFile {
                        name,
                        description,
                        tier,
                        tools,
                        skills,
                        hosting,
                    },
                    body,
                )
            },
        );
    round_trips("role", fields, |(fields, body)| {
        holds(&RoleKind, "roles/reviewer.md", &fields, Some(&body))
    });
}

/// A day as a file writes it, from 1970 on.
fn day() -> impl Strategy<Value = Day> {
    (1970..2100_u32, 1..=12_u32, 1..=28_u32).prop_map(|(year, month, day)| {
        serde_json::from_value(Value::String(format!("{year}-{month:02}-{day:02}"))).unwrap()
    })
}

/// A table of conditions as a file writes it: names and settings as a harness reports them most
/// of the time, and now and then a text that is none.
fn conditions() -> impl Strategy<Value = BTreeMap<String, String>> {
    let word = || one_of(vec!["speed", "fast", "inference_geo", "us", "standard"]);
    prop::collection::btree_map(word(), word(), 0..3)
}

/// The neutral conditions as a file writes them: a setting, or a list of settings that is now
/// and then empty or names a setting twice.
fn neutral() -> impl Strategy<Value = BTreeMap<String, NeutralSettings>> {
    let word = || {
        one_of(vec![
            "speed",
            "normal",
            "inference_geo",
            "global",
            "standard",
        ])
    };
    let settings = prop_oneof![
        word().prop_map(NeutralSettings::One),
        prop::collection::vec(word(), 0..4).prop_map(NeutralSettings::List),
    ];
    prop::collection::btree_map(word(), settings, 0..3)
}

/// The prices of a model from a day as a file writes them, now and then with a lifetime that is
/// none.
fn price_entry() -> impl Strategy<Value = PriceEntry> {
    let lifetime = one_of(vec!["5m", "1h", "30s", "0m"]);
    (
        (
            day(),
            conditions(),
            prop::option::of(prop_oneof![0..1_000_000_u64, Just(u64::MAX >> 10)]),
        ),
        (
            prop::option::of(amount()),
            prop::option::of(amount()),
            prop::option::of(amount()),
            prop::collection::btree_map(lifetime, amount(), 0..3),
        ),
    )
        .prop_map(
            |((from, when, prompt_above), (input, output, cache_read, cache_write))| PriceEntry {
                from,
                when,
                prompt_above,
                input,
                output,
                cache_read,
                cache_write,
            },
        )
}

#[test]
fn a_price_table_round_trips() {
    let spelling = one_of(vec!["claude-opus-5-5", "claude-haiku-4-5", "m-1", "a b"]);
    let model = (
        prop::collection::vec(spelling, 0..3),
        prop::option::of(prop_oneof![1..2_000_000_u64, Just(1_u64 << 53)]),
        prop::collection::vec(price_entry(), 0..3),
    )
        .prop_map(|(names, window, prices)| ModelEntry {
            names,
            window,
            prices,
        });
    let unit = (
        one_of(vec!["web_search_requests", "web_fetch_requests"]),
        day(),
        amount(),
    )
        .prop_map(|(unit, from, per_million)| UseEntry {
            unit,
            from,
            per_million,
        });
    let fields = (
        day(),
        neutral(),
        prop::collection::vec(model, 0..3),
        prop::collection::vec(unit, 0..3),
    )
        .prop_map(|(as_of, neutral, models, uses)| PricesFile {
            as_of,
            neutral,
            models,
            uses,
        });
    round_trips("prices", fields, |fields| {
        holds(&PricesKind, "prices.toml", &fields, None)
    });
}

/// The rules for using the accounts, as a file writes them: each left out or written, a share now
/// and then as a text that is none, and what differs for a provider.
fn rules_of_use() -> impl Strategy<Value = accounts::UseEntry> {
    let share = || {
        prop_oneof![
            6 => (1_u32..=100).prop_map(|of| format!("{of}%")),
            1 => one_of(vec!["0%", "101%", "90", "0.9", ""]),
        ]
    };
    let provider = (name::<ProviderName>(), every::<BetweenSubscriptions>()).prop_map(
        |(name, between_subscriptions)| {
            let its = ProviderUse {
                between_subscriptions,
            };
            (name, its)
        },
    );
    (
        prop::option::of(every::<Chosen>()),
        prop::option::of(share()),
        prop::option::of(share()),
        prop::option::of(every::<BetweenSubscriptions>()),
        prop::option::of(every::<WhenAllUsed>()),
        prop::collection::vec(provider, 0..3),
    )
        .prop_map(
            |(strategy, new_sessions_until, rotate_at, between, when_all_used, provider)| {
                accounts::UseEntry {
                    strategy,
                    new_sessions_until,
                    rotate_at,
                    between_subscriptions: between,
                    when_all_used,
                    provider: provider.into_iter().collect::<BTreeMap<_, _>>(),
                }
            },
        )
}

#[test]
fn an_accounts_file_round_trips() {
    let ids = prop::option::of(prop_oneof![
        6 => id(AccountId::new).prop_map(|id| id.to_string()),
        1 => text(),
    ]);
    // A folder below the person's, written with either separator, a folder written whole, and
    // now and then a text that is neither.
    let config_dir = prop_oneof![
        3 => (name_text(), prop::sample::select(vec!["/", "\\"]))
            .prop_map(|(name, separator)| format!("~{separator}{name}")),
        3 => folder().prop_map(String::from),
        1 => text(),
    ];
    let profile = (
        prop::option::weighted(0.2, name::<LandscapeName>()),
        name::<HarnessName>(),
        config_dir,
    )
        .prop_map(|(node, harness, config_dir)| ProfileEntry {
            node,
            harness,
            config_dir,
        });
    let account = (
        ids,
        name::<AccountName>(),
        name::<ProviderName>(),
        every::<AccountKind>(),
        prop::collection::vec(name::<Tag>(), 0..3),
        prop::option::weighted(
            0.3,
            prop_oneof![
                4 => handle().prop_map(|handle| handle.as_str().to_owned()),
                1 => text(),
            ],
        ),
        prop::option::of(amount()),
        prop::collection::vec(profile, 0..3),
    )
        .prop_map(
            |(id, name, provider, kind, tags, key, budget_per_day_usd, profiles)| AccountEntry {
                id,
                name,
                provider,
                kind,
                tags,
                key,
                budget_per_day_usd,
                profiles,
            },
        );
    // An order that names each account, now and then turned round or without the first of them.
    let fields = (
        prop::collection::vec(account, 0..4),
        prop::option::of(rules_of_use()),
        0_u8..4,
    )
        .prop_map(|(accounts, using, order)| {
            // The rules of a provider are of one that an account has, but where the file has no order.
            let using = using.map(|mut using| {
                if order > 0 {
                    let its = std::mem::take(&mut using.provider).into_values();
                    let of = accounts.iter().map(|account| account.provider.clone());
                    using.provider = of.zip(its).collect();
                }
                using
            });
            let names = accounts.iter().map(|account| account.name.clone());
            let order = match order {
                0 => None,
                1 => Some(names.collect()),
                2 => Some(names.rev().collect()),
                _ => Some(names.skip(1).collect()),
            };
            AccountsFile {
                order,
                using,
                accounts,
            }
        });
    round_trips("accounts", fields, |fields| {
        holds(&AccountsKind, "accounts.toml", &fields, None)
    });
}

#[test]
fn no_text_makes_a_reader_panic() {
    // Any text, a text made of the marks of the grammars, and either one as a front matter.
    let marks = "[\\[\\]{}:,\"'#&*!|>@%=.\\- \\n\\ta-z0-9]{0,200}";
    let texts = prop_oneof![any::<String>(), marks.prop_map(|text| text)];
    let both = (texts.clone(), texts).prop_flat_map(|(front, body)| {
        prop::sample::select(vec![front.clone(), format!("---\n{front}\n---\n{body}")])
    });
    let mut runner = TestRunner::new(hive_core::strategy::config());
    runner
        .run(&both, |text| {
            for format in FORMATS {
                // Each either reads or gives its one problem: neither may panic.
                let _ = format::read::<Value>(format, &text);
                let _ = format::syntax(format, &text);
            }
            Ok(())
        })
        .unwrap_or_else(|error| {
            panic!("a reader of crates/hive-registry/src/format did not take a text: {error}")
        });
}

#[test]
fn a_value_round_trips_through_each_format() {
    let mut runner = TestRunner::new(hive_core::strategy::config());
    runner
        .run(&(object(), text()), |(value, body)| {
            for format in FORMATS {
                let written = format::write(format, &value, Some(&body));
                let read = format::read::<Value>(format, &written);
                prop_assert!(
                    read.is_ok(),
                    "{:?} did not read back what format::write wrote: {:?} gave {:?}",
                    format,
                    written,
                    read.err()
                );
                if let Ok(read) = read {
                    prop_assert_eq!(&read.fields, &value, "{:?} wrote {:?}", format, written);
                    if format == Format::Markdown {
                        prop_assert_eq!(read.body.as_deref(), Some(body.as_str()));
                    }
                }
            }
            Ok(())
        })
        .unwrap_or_else(|error| {
            panic!("a value does not round trip through crates/hive-registry/src/format/write.rs and its reader: {error}")
        });
}

/// The files of the clean fixtures, by their path below `fixtures/clean/` with `/`, and their text.
fn clean_fixtures() -> Vec<(String, String)> {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("clean");
    let mut found = Vec::new();
    let mut folders = vec![folder.clone()];
    while let Some(next) = folders.pop() {
        for entry in std::fs::read_dir(&next).unwrap_or_else(|error| panic!("{error}")) {
            let path = entry.unwrap_or_else(|error| panic!("{error}")).path();
            if path.is_dir() {
                folders.push(path);
            } else if let Ok(below) = path.strip_prefix(&folder) {
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
                    .replace("\r\n", "\n");
                found.push((below.display().to_string().replace('\\', "/"), text));
            }
        }
    }
    found.sort();
    found
}

/// The lines of a file that hold a value, by their index: `key = value` in TOML, and `key: value`
/// in the front matter of Markdown.
fn value_lines(path: &str, text: &str) -> Vec<usize> {
    let markdown = path.ends_with(".md");
    let mut inside = false;
    text.lines()
        .enumerate()
        .filter(|(index, line)| {
            if markdown {
                if line.trim_end() == "---" {
                    inside = *index == 0;
                    return false;
                }
                inside && line.contains(": ") && !line.starts_with('#')
            } else {
                line.contains(" = ") && !line.trim_start().starts_with('#')
            }
        })
        .map(|(index, _)| index)
        .collect()
}

/// The ways in which [`seeded_line`] puts a token into a line.
const WAYS: usize = 11;

/// A line of a file with a token put in it, in one of [`WAYS`] ways. In its value: as a text, as a
/// value of the wrong type, under an unknown key beside it, in a string left open, and as the
/// first item of a list where the value is one. Where a key, a table or a tag stands: as the key of
/// the line, as a table above the key, as a table or a tag of the value (a header of a table
/// before the line in TOML), as a key within the value or a tag of the key, as an array of tables
/// before the line in TOML or an alias as the value in YAML, and as a key written twice.
fn seeded_line(line: &str, markdown: bool, way: usize, token: &str) -> String {
    let (key, value) = if markdown {
        line.split_once(": ").unwrap_or((line, ""))
    } else {
        line.split_once(" = ").unwrap_or((line, ""))
    };
    let joined = |value: String| {
        if markdown {
            format!("{key}: {value}")
        } else {
            format!("{key} = {value}")
        }
    };
    let value = value.trim();
    let bare = key.trim_start();
    let indent = &key[..key.len() - bare.len()];
    match (way, markdown) {
        (0, false) => joined(format!("\"{token}\"")),
        (0, true) => joined(token.to_owned()),
        (1, false) if value.starts_with('{') => joined(format!("[\"{token}\"]")),
        (1, false) => joined(format!("{{ x = \"{token}\" }}")),
        (1, true) if value.starts_with('[') => joined(format!("{{x: {token}}}")),
        (1, true) => joined(format!("[{token}]")),
        (2, false) => format!("colour = \"{token}\"\n{line}"),
        (2, true) => format!("colour: {token}\n{line}"),
        (3, _) => joined(format!("\"{token}")),
        (4, false) => match value.strip_prefix('[') {
            Some(rest) => joined(format!("[\"{token}\", {rest}")),
            None => joined(format!("[\"{token}\"]")),
        },
        (4, true) => match value.strip_prefix('[') {
            Some(rest) => joined(format!("[{token}, {rest}")),
            None => joined(format!("[{token}]")),
        },
        (5, false) => format!("{indent}{token} = {value}"),
        (5, true) => format!("{indent}{token}: {value}"),
        (6, false) => format!("{indent}{token}.{bare} = {value}"),
        (6, true) => format!("{indent}{token}: {{{bare}: {value}}}"),
        (7, false) => format!("[{token}]\n{line}"),
        (7, true) => joined(format!("!{token} {value}")),
        (8, false) => joined(format!("{{ {token} = 1 }}")),
        (8, true) => format!("{indent}!{token} {bare}: {value}"),
        (9, false) => format!("[[{token}]]\n{line}"),
        (9, true) => joined(format!("*{token}")),
        (_, false) => format!("{indent}{token} = {value}\n{indent}{token} = {value}"),
        (_, true) => format!("{indent}{token}: {value}\n{indent}{token}: {value}"),
    }
}

/// A file of rules whose own check refuses each of its rules, so that a problem is said of the
/// file wherever a token stands in it.
const REFUSED_RULES: &str = r#"[cache_guard]
large = 150000

[[rule]]
name = "look-at-each-call"
at = ["tool.before_call"]
do = "template"
template = "look"
runs = "agent"
limit = "30m"

[[rule]]
name = "no-force-push"
at = ["tool.before_call"]
do = "deny"
text = "a deny takes no text"
unreachable = "closed"
reports = true

[rule.when]
harness = "claude-code"
typed = "person"
tool = ["Bash"]
class = ["execute"]
input = ["push --force"]
"#;

/// The problems of the file of rules `text`.
fn problems_of_rules(text: &str) -> Vec<Problem> {
    let memory = hive_registry::file::Memory::new();
    memory.write(
        &PathBuf::from("installation").join("rules.toml"),
        text.as_bytes(),
    );
    hive_registry::registry::load(
        &hive_registry::kinds::every(),
        &[Root::Home("installation".into())],
        &memory,
    )
    .problems()
    .to_vec()
}

/// A problem of the file of rules may name a rule by its checked name, and repeats nothing else of
/// the file (the module doc of `hive_registry::problem`): no text in any place of a rule, in the
/// form of a name as well, which a token of the test below never has, and no name that does not
/// check.
#[test]
fn a_problem_of_the_rules_repeats_nothing_of_the_file_but_a_checked_name() {
    // The line of each place of the file, and the line with a secret in it.
    let places = [
        ("large = 150000", "large = \"kept-secret\""),
        ("name = \"no-force-push\"", "name = \"Kept Secret\""),
        ("at = [\"tool.before_call\"]", "at = [\"kept.secret\"]"),
        ("do = \"deny\"", "do = \"kept-secret\""),
        ("template = \"look\"", "template = \"kept-secret\""),
        ("runs = \"agent\"", "runs = \"kept-secret\""),
        ("limit = \"30m\"", "limit = \"kept-secret\""),
        (
            "text = \"a deny takes no text\"",
            "text = \"kept-secret\"\nreason = \"kept-secret\"",
        ),
        ("unreachable = \"closed\"", "unreachable = \"kept-secret\""),
        ("reports = true", "reports = \"kept-secret\""),
        ("harness = \"claude-code\"", "harness = \"kept-secret\""),
        ("typed = \"person\"", "typed = \"kept-secret\""),
        ("tool = [\"Bash\"]", "tool = [\"kept-secret\", \"\"]"),
        ("class = [\"execute\"]", "class = [\"kept-secret\"]"),
        (
            "input = [\"push --force\"]",
            "input = [\"kept-secret\", \"\"]",
        ),
    ];
    let keys = REFUSED_RULES
        .lines()
        .filter_map(|line| line.split_once(" = "))
        .map(|(key, _)| key)
        .collect::<std::collections::BTreeSet<_>>();
    let covered = places
        .iter()
        .filter_map(|(line, _)| line.split_once(" = "))
        .map(|(key, _)| key)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(covered, keys, "a secret stands at each key of the file");
    // The file reads, so that the check of the kind says each of these. A file that did not read
    // would have one problem, of its reading, and no message of the kind would be held here.
    let said: Vec<String> = problems_of_rules(REFUSED_RULES)
        .into_iter()
        .map(|problem| problem.message)
        .collect();
    assert_eq!(said.len(), 4, "{said:#?}");
    for part in [
        "an agent stands only on",
        "needs `reason`",
        "takes no `text`",
        "fails open",
    ] {
        assert!(
            said.iter().any(|said| said.contains(part)),
            "{part}: {said:#?}"
        );
    }
    for (line, with_a_secret) in places {
        assert!(REFUSED_RULES.contains(line), "{line}");
        let text = REFUSED_RULES.replace(line, with_a_secret);
        let problems = problems_of_rules(&text);
        assert!(!problems.is_empty(), "the file is refused:\n{text}");
        for problem in problems {
            assert!(
                !problem.to_string().to_lowercase().contains("secret"),
                "the problem `{problem}` repeats what stands at `{line}`"
            );
        }
    }
}

#[test]
fn no_message_repeats_a_value_a_key_a_table_or_a_tag_of_its_file() {
    use hive_registry::file::{Memory, Root};
    use hive_registry::kinds::every;
    use hive_registry::registry::load;

    let mut fixtures = clean_fixtures();
    assert!(fixtures.len() > 10, "the clean fixtures are read");
    fixtures.push((
        "installation/rules.toml".to_owned(),
        REFUSED_RULES.to_owned(),
    ));
    let held: Vec<(usize, usize)> = fixtures
        .iter()
        .enumerate()
        .flat_map(|(file, (path, text))| {
            value_lines(path, text)
                .into_iter()
                .map(move |line| (file, line))
        })
        .collect();
    let roots = [
        Root::Home("installation".into()),
        Root::Repository("repo-a".into()),
        Root::Repository("repo-b".into()),
    ];
    let kinds = every();
    let cases = (prop::sample::select(held), 0..WAYS, "[a-zA-Z]{40}");
    let mut runner = TestRunner::new(hive_core::strategy::config());
    runner
        .run(&cases, |((file, line), way, token)| {
            let memory = Memory::new();
            let mut changed = String::new();
            for (index, (path, text)) in fixtures.iter().enumerate() {
                let file_path = path
                    .split('/')
                    .fold(std::path::PathBuf::new(), |folder, name| folder.join(name));
                let text = if index == file {
                    let markdown = path.ends_with(".md");
                    let lines: Vec<String> = text
                        .lines()
                        .enumerate()
                        .map(|(at, written)| {
                            if at == line {
                                seeded_line(written, markdown, way, &token)
                            } else {
                                written.to_owned()
                            }
                        })
                        .collect();
                    changed = format!("{}\n", lines.join("\n"));
                    changed.clone()
                } else {
                    text.clone()
                };
                memory.write(&file_path, text.as_bytes());
            }
            let snapshot = load(&kinds, &roots, &memory);
            for problem in snapshot.problems() {
                prop_assert!(
                    !problem.to_string().contains(&token),
                    "the problem `{}` repeats a value of {}:\n{}",
                    problem,
                    fixtures[file].0,
                    changed
                );
            }
            Ok(())
        })
        .unwrap_or_else(|error| {
            panic!("a message repeats a value, a key, a table or a tag of its file; a message names the path and what was expected there, and never what was found: {error}")
        });
}
