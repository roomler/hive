# Pricing against a reference

The recorded request lists of three versions of Claude Code, and the totals that a reference usage tool gives for them. The test `three_versions_are_priced_to_the_totals_of_the_reference_within_rounding` of `hive-store` reads them, and so does the test of the importer in `crates/hive/tests/pricing.rs`.

Each folder is one version, `claude-code-<version>`, and holds:

- a folder for each recording, with the files that the scrubber of the test kit wrote: `recording.json`, `scrubbed.json` and `transcript.jsonl`;
- `reference.json`, the totals of the tool;
- `prices.json`, the prices that the tool used, as a price table of Hive.

| Version | Recordings | Requests | Models |
|---|---|---|---|
| 2.1.332 | `first-session`, a copy of the fixture of `hive-claude` | 7 | claude-opus-5-5 |
| 2.1.346 | `p1-sitting`, a session of three invented prompts, recorded for this fixture | 4 | claude-opus-5-5, claude-haiku-5-5 |
| 2.1.347 | the nine recordings of release 2.1.347, copies of the fixtures of `hive-claude` | 24 | claude-sonnet-5-5, claude-haiku-5-5 |

## The reference

The tool is ccusage 20.1.3, run by hand on the transcripts of these folders alone, with the prices that its release carries and no fetch of prices:

```text
CLAUDE_CONFIG_DIR=<folder> DO_NOT_TRACK=1 ccusage claude daily --json --breakdown --offline --mode calculate --timezone UTC
```

where `<folder>/projects/<project>/` holds a copy of each `transcript.jsonl` of one version. Its totals by model and of the whole are written to the micro-dollar, rounded half up from what it printed, so `digits` is 6. `priced` is the day of the release of the tool, whose prices are fixed with it.

The prices of `prices.json` are those that the tool used, read back by pricing invented lines of one class and one model each: dollars a million tokens of input, output, a read of the cache, a write for five minutes and a write for an hour.

| Model | Input | Output | Read | Write, 5 minutes | Write, an hour |
|---|---|---|---|---|---|
| claude-opus-5-5 | 4 | 20 | 0.20 | 5 | 8 |
| claude-sonnet-5-5 | 2 | 10 | 0.10 | 2.50 | 4 |
| claude-haiku-5-5 | 0.10 | 0.50 | 0.01 | 0.125 | 0.20 |

No request of the recordings has a prompt above 200,000 tokens or a web search, so the table holds no row for a long prompt and no use. The tool gave no web search a price.
