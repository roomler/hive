//! The patterns that ship with Hive: forms with a fixed shape alone, as a provider gives them to the
//! keys that it hands out.
//!
//! One line for each pattern. A form is found only where neither a letter nor a digit stands right
//! before it, so that a row of base64 that happens to hold its beginning is none. In such a row one sign in 32 is
//! neither, so a form whose beginning is short is still found by chance: what else speaks against it stands in
//! [`BY_CHANCE`] and [`ENDS`].

/// A pattern that ships with Hive and is written as forms.
pub(super) struct Shipped {
    /// Its name.
    pub(super) name: &'static str,
    /// How many of the first bytes of what it finds stay: the name of a setting, or the word that says
    /// what follows.
    pub(super) keeps: usize,
    /// Its forms.
    pub(super) forms: &'static [&'static str],
}

const fn all(name: &'static str, forms: &'static [&'static str]) -> Shipped {
    let keeps = 0;
    Shipped { name, keeps, forms }
}

/// The patterns.
pub(super) const SHIPPED: &[Shipped] = &[
    all("age-key", &["AGE-SECRET-KEY-1[0-9A-Z]{58}"]),
    all("anthropic-key", &["sk-ant-[A-Za-z0-9_-]{20,250}"]),
    all(
        "atlassian-token",
        &[
            "ATATT3[A-Za-z0-9_=-]{100,300}",
            "ATCTT3[A-Za-z0-9_=-]{100,300}",
        ],
    ),
    all("aws-access-key", &["AKIA[A-Z2-7]{16}", "ASIA[A-Z2-7]{16}"]),
    Shipped {
        name: "azure-storage-key",
        keeps: "AccountKey=".len(),
        forms: &["AccountKey=[A-Za-z0-9+/]{86}={2}"],
    },
    Shipped {
        name: "bearer-token",
        keeps: "Bearer ".len(),
        forms: &[
            "Bearer [A-Za-z0-9._~+/=-]{20,1000}",
            "bearer [A-Za-z0-9._~+/=-]{20,1000}",
        ],
    },
    all("cargo-token", &["cio[A-Za-z0-9]{32}"]),
    all("databricks-token", &["dapi[a-f0-9]{32}"]),
    all(
        "digitalocean-token",
        &[
            "dop_v1_[a-f0-9]{64}",
            "doo_v1_[a-f0-9]{64}",
            "dor_v1_[a-f0-9]{64}",
        ],
    ),
    all(
        "docker-token",
        &[
            "dckr_pat_[A-Za-z0-9_-]{20,60}",
            "dckr_oat_[A-Za-z0-9_-]{20,60}",
        ],
    ),
    all(
        "github-token",
        &[
            "ghp_[A-Za-z0-9]{36,250}",
            "gho_[A-Za-z0-9]{36,250}",
            "ghu_[A-Za-z0-9]{36,250}",
            "ghs_[A-Za-z0-9_.-]{36,900}",
            "ghr_[A-Za-z0-9]{36,250}",
            "github_pat_[A-Za-z0-9_]{36,250}",
        ],
    ),
    all(
        "gitlab-token",
        &[
            "glpat-[A-Za-z0-9_.-]{20,300}",
            "gldt-[A-Za-z0-9_.-]{20,300}",
            "glrt-[A-Za-z0-9_.-]{20,300}",
            "glptt-[A-Za-z0-9_.-]{20,300}",
            "glcbt-[A-Za-z0-9_.-]{20,300}",
            "gloas-[A-Za-z0-9_.-]{20,300}",
        ],
    ),
    all("google-api-key", &["AIza[A-Za-z0-9_-]{35}"]),
    all(
        "google-oauth-secret",
        &["GOCSPX-[A-Za-z0-9_-]{28}", r"ya29\.[A-Za-z0-9_-]{20,900}"],
    ),
    all("grafana-token", &["glsa_[A-Za-z0-9]{32}_[a-f0-9]{8}"]),
    all("groq-key", &["gsk_[A-Za-z0-9]{52}"]),
    all("huggingface-token", &["hf_[A-Za-z0-9]{34,60}"]),
    all("linear-key", &["lin_api_[A-Za-z0-9]{40}"]),
    all("notion-token", &["ntn_[A-Za-z0-9]{40,60}"]),
    all("npm-token", &["npm_[A-Za-z0-9]{36}"]),
    all(
        "openai-key",
        &[
            "sk-proj-[A-Za-z0-9_-]{40,250}",
            "sk-svcacct-[A-Za-z0-9_-]{40,250}",
            "sk-admin-[A-Za-z0-9_-]{40,250}",
            "sk-[A-Za-z0-9]{48}",
        ],
    ),
    all("openrouter-key", &["sk-or-v1-[a-f0-9]{64}"]),
    all("pypi-token", &["pypi-AgE[A-Za-z0-9_-]{50,500}"]),
    all(
        "sendgrid-key",
        &[r"SG\.[A-Za-z0-9_-]{22}\.[A-Za-z0-9_-]{43}"],
    ),
    all(
        "shopify-token",
        &["shpat_[A-Fa-f0-9]{32}", "shpss_[A-Fa-f0-9]{32}"],
    ),
    all(
        "slack-token",
        &[
            "xoxa-[A-Za-z0-9-]{20,250}",
            "xoxb-[A-Za-z0-9-]{20,250}",
            "xoxe-[A-Za-z0-9-]{20,250}",
            r"xoxe\.xox[bp]-[A-Za-z0-9-]{20,250}",
            "xoxp-[A-Za-z0-9-]{20,250}",
            "xoxr-[A-Za-z0-9-]{20,250}",
            "xoxs-[A-Za-z0-9-]{20,250}",
            "xapp-[0-9]-[A-Z0-9]{8,20}-[0-9]{8,20}-[a-f0-9]{32,100}",
        ],
    ),
    Shipped {
        name: "slack-webhook",
        keeps: "hooks.slack.com/services/".len(),
        forms: &[r"hooks\.slack\.com/services/T[A-Z0-9]{6,14}/B[A-Z0-9]{6,14}/[A-Za-z0-9]{20,30}"],
    },
    all(
        "stripe-key",
        &[
            "sk_live_[A-Za-z0-9]{20,250}",
            "sk_test_[A-Za-z0-9]{20,250}",
            "rk_live_[A-Za-z0-9]{20,250}",
            "rk_test_[A-Za-z0-9]{20,250}",
            "whsec_[A-Za-z0-9+/=]{30,100}",
        ],
    ),
    all(
        "supabase-token",
        &["sbp_[a-f0-9]{40}", "sb_secret_[A-Za-z0-9_-]{20,60}"],
    ),
    all(
        "vault-token",
        &[r"hvs\.[A-Za-z0-9_-]{24,250}", r"hvb\.[A-Za-z0-9_-]{24,250}"],
    ),
    all("xai-key", &["xai-[A-Za-z0-9]{70,90}"]),
];

/// The forms with so short a beginning, and with so few signs that base64 has not, that drawn base64 holds one of them
/// in 512 MiB or more often. The id of a key of AWS is among them for the fonts, whose bytes are not drawn: 460 MiB of them
/// held five. None is found in the midst of a long row of base64
/// ([`in_a_row`](super::beside::in_a_row)). A test works out the chance of every form and holds it against this list.
pub(super) const BY_CHANCE: [&str; 6] = [
    "AIza[A-Za-z0-9_-]{35}",
    "AKIA[A-Z2-7]{16}",
    "ASIA[A-Z2-7]{16}",
    "cio[A-Za-z0-9]{32}",
    "hf_[A-Za-z0-9]{34,60}",
    "sk-[A-Za-z0-9]{48}",
];

/// Those of them of which base64 in short rows holds one as well, as its lines of 76 signs and the hashes of a lock file
/// are. A key of such a form is as long as the form, so none is found where a letter or a digit goes on right behind it
/// and the row around it is one of base64.
pub(super) const ENDS: [&str; 1] = ["cio[A-Za-z0-9]{32}"];

/// The name of the pattern whose finds are the ids of keys, which stand in a signed link as well
/// ([`in_a_link`](super::beside::in_a_link)).
pub(super) const IDS: &str = "aws-access-key";

/// The names of an AWS secret key, whose forty signs say nothing of themselves.
pub(super) const AWS_SECRET_NAMES: [&str; 4] = [
    "aws_secret_access_key",
    "AWS_SECRET_ACCESS_KEY",
    "SecretAccessKey",
    "secretAccessKey",
];
