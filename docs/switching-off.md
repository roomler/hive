# Switching the old tools off

Hive replaces a set of tools that grew one at a time around the sessions of a harness ([Architecture, section 10](architecture.md#10-what-this-replaces)). They are switched off one by one, by the person, each after Hive has done the same work beside it. This page is the checklist, with the way back for each step. Nothing is deleted: a tool that is off keeps its files and its data.

## How one tool is switched off

1. **Name it.** Write its programs into the file `old-tools.toml` of Hive's home ([below](#the-list-of-the-old-tools)). `hive doctor` then says where its hooks, its status line and its plugins still stand. It looks [nowhere else](#what-the-doctor-does-not-see).
2. **Let both run**, for three working days, or for one full rotation of each cause where that takes longer. Where their numbers differ, find out why before going on ([below](#where-the-numbers-differ)).
3. **Look at the table.** What Hive has to have shown stands there for each tool. Where this build does not do it yet, the tool stays.
4. **Keep a copy** of the entry that you take out of the settings, with the `matcher` of its group: that is the way back.
5. **Take the entry out**, at the file, the line and the point that `hive doctor` names, and only where the command there is the one that it shows. Take out as well what it does not see, and start the sessions again that run, so that none goes on with the settings of before.
6. **Run `hive doctor`** once more. It names the tool no longer. That says that the settings which it read do not name the tool, and not that it is gone from the machine.

One tool at a time. Where something is missing after a step, the last tool is the one to bring back.

## The tools, in their order

| | Tool | Key in the list | What Hive has to have shown beside it | In this build |
|---|---|---|---|---|
| 1 | the status-line module | `status_line` | the countdown of the cache, the cost of the next message and the limits, and a [rotation](concepts/rotation.md) by hand | in part: `hive cache`, `hive accounts` and the cockpit show the numbers, and no rotation is built |
| 2 | the handoff guard | `handoff_guard` | an exit, a clear and a resume that wait for a current handoff | not yet |
| 3 | the idle-handoff timer | `idle_handoff` | a handoff of an idle session while its [cache](concepts/cache.md) is warm | not yet |
| 4 | the account-switch tool | `account_switch` | the price of each session across a switch, and a session that goes on under another [account](concepts/account.md) | not yet |
| 5 | the session-restore tool | `session_restore` | the sessions of before a reboot, each continued | not yet |
| 6 | the relay convention | `relay` | the question of a worker in the [inbox](concepts/needs-you.md), and its answer back at the worker | not yet |
| 7 | the coordinator skill | `coordinator` | a run of a [swarm](concepts/swarm.md), from its goal to its merge | it stays until phase 3 |

## The list of the old tools

Hive ships no names of old tools and guesses none, since a hook with a like name may be another tool's. The person names them, in `old-tools.toml` in the home of Hive (`~/.hive`, or `%USERPROFILE%\.hive` on Windows):

```toml
# ~/.hive/old-tools.toml
[handoff_guard]
programs = ["example-guard.mjs"]

[status_line]
programs = ["example/status.py"]
plugins = ["example-status@example-market"]
```

- `programs` names what its hooks run: the name of a file, or a path that ends in it. The doctor sees the tool wherever that file name stands as a word in a command, whatever the path before it, since a path can be written in many ways. A plain name such as `status.py` is therefore seen in other commands too, which costs a look. The path counts for the way out: it is given for that script alone. Write a path of Windows with `/` or in single quotes, since in double quotes TOML reads `\t` as a tab.
- `plugins` names its plugins of the harness, as `enabledPlugins` of the settings has them, with the market after the `@`.

`hive doctor` reads the file at each run, and nothing else in Hive does. It looks at the settings of each profile, of the project of the folder that it runs in, and of the machine, and changes none of them. It says of each tool:

- **where it stands**: the file and the line, the points of its hooks, the status line or the plugin, and the command as it stands there. A value that the [sanitizer](concepts/sanitizer.md) finds in it is masked. It knows the values that Hive's vault holds: a token that the vault does not hold is shown as it stands, so look at the report before you pass it on;
- **which of the two acts**: in a session that the person starts, the tool acts and Hive only records. In a session that Hive launched both act, since a [rule](concepts/interceptor.md) of Hive's acts there. The harness runs one status line, and Hive's prints what the person's own prints;
- **the way out**, or until when the tool stays. A way out is given for one plain form of a command alone: an interpreter, the script, and bare options, as in `node /path/example-guard.mjs --quiet`. Every other command in which the tool is seen is shown for the person to judge, since it may run something else as well, as Hive's own hook. So is an entry that has to do with two tools of the list, or whose name tells two scripts or is seen in such another command as well.

A hook that the list does not name is counted and is not called a leftover.

### What the doctor does not see

A tool can stand in more places than the settings. Of the settings, the doctor reads the hooks, the status line, `enabledPlugins`, and these other members that run a program: `apiKeyHelper`, `awsAuthRefresh`, `awsCredentialExport`, `fileSuggestion`, `gcpAuthRefresh`, `otelHeadersHelper`, `policyHelper`, `processWrapper` and `subagentStatusLine`. It does not look at a skill, an entry that starts a program at logon, an MCP server, a file of instructions such as `CLAUDE.md`, or the files of a plugin, and says so in its report. The relay convention and the coordinator skill are mostly such. The person looks there by hand. Of the project settings, it reads those of the folder that it runs in and of no other.

## The way back

| What was taken out | How it comes back |
|---|---|
| a hook | put the copy of its entry back under the same point of `hooks` in the same file, in a group with the same `matcher` |
| a plugin | set it under `enabledPlugins` to what stood there: `true`, or its list of versions |
| the status line that Hive's runs | run `hive setup claude --undo`, put the old `statusLine` back, and run `hive setup claude`, which keeps it and runs it again. For a profile in another folder, `--config-dir <folder>` stands behind both commands |

Hive's own hooks stay through all of this. To take Hive out instead, see [Take Hive out](install.md#take-hive-out).

## Where the numbers differ

| Number | Why the two can differ |
|---|---|
| the clock of the cache | Hive keeps one clock for each model of a session, and moves it by each request that reads or writes the cache. A tool that counts from another moment, as from the end of a turn, shows another time |
| the cost of the next message | Hive takes the prices of its own table at the time of the request. A tool with prices of its own can have others |
| the limits | Hive shows the last reading of a window with its age. A tool that asks at another time has another reading |

A difference that none of these explains is a fault of one of the two, and the tool stays until it is found.
