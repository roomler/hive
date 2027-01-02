The files that the tests of the canary read in place of the network, of the adapter's fixtures
and of the programs of a session. Every value in them is invented. `registry.json` is the answer
of the registry of npm for the harness's package, cut down to the tag `latest` and the times of
its releases.

`stand-in/` holds the programs that stand in for the harness, for `hive-pty` and for Hive's
commands, so that a test runs a whole session with no model, and the screens that the stand-in
harness shows. Its `launching.mjs` stands in for what Hive does to a session that it launches, in
the process of a test or behind the stand-in of Hive's daemon, and `start.mjs` says the start of a
process as Hive writes it into its record of a session. `cost/` holds answers of `GET
/v1/cost?by=project` in the form of the API, and what `hive import check` prints, as the session
step reads them. `kill.mjs` is no stand-in: it looks for a process that a stand-in named, and ends one
that a test may have left running, by its id and its start together.

`shapes/` holds an invented adapter for the step of the shapes. Its folders `hooks/`,
`transcripts/` and `telemetry/` stand for the adapter's folders of fixtures, with a folder
`release-<v>/` per release and a folder per run: release 0.1.0 recorded a transcript only, and
release 0.2.0 every surface, with a run `canary` that holds all four. `night/` is the fixture of a
night that changed nothing, which a test alters to seed a change of shape. Each run is scrubbed
under the rules of its `scrubbed.json`, and holds no planted value.

`provider/` holds the provider's reports of cost and of usage for the canary's key, in the form of
the examples of the provider's pages "Get Cost By Dimension" and "Get Token Usage By Dimension": a
row for each day that has use, the greatest first, with its dimensions under `group`, of which only
the key is asked for, and its figures under `cost` or `usage`, amounts in decimal cents, and the
time that each report was made. Beside them lies `hive-cost.json`, Hive's answer of
`GET /v1/cost?by=project` for a session of the first day, as the smoke compares them.
