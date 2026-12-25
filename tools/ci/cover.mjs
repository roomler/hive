// Usage: node tools/ci/cover.mjs <shard> <of> <--workspace | -p crate [-p crate ...]> [--tests <none | -p crate [-p crate ...]>]
//
// Runs the tests of one shard under nextest with line coverage measured, and writes the report to
// target/lcov.info. `just cover` calls it, and CI calls that. Once the tests passed, it writes to
// target/tested.json which slice of the tests of which crates it ran, for the merge of the reports,
// which holds that no chosen crate was left out (tools/ci/coverage.mjs).
//
// After `--tests` stand the crates whose tests are built and run, where they are not all of the
// crates before it. CI divides the crates among its shards so (tools/ci/crates.mjs), and the report
// is still one of every chosen crate: the tests of one crate run the lines of another. The word
// `none` after `--tests` says that the shard has no test of this change: nothing is built, and the
// report is written empty. Nothing after `--tests` is refused, since a list that was lost on its way
// looks like that, and so is `none` beside `--workspace`, of which every part has crates.
//
// It is two steps, so that each has an answer of its own. The first runs the tests, and its code
// is the answer of the tests. The second writes the report.
//
// Where the chosen crates hold no code to measure, the tool behind the report ends with an error:
// "no coverage data found". That is the case for a crate that is still a skeleton and whose only
// test is for another system. Nothing to measure is no failure. The report is then written empty,
// and the merge of the reports reads the crate as one with nothing to measure. Any other failure of
// the report stays a failure.
//
// The tests of several crates run the programs of the test kit. Cargo builds them with the tests of
// the kit, before the first test of the run starts, and the script tells the tests where they are
// (`PROGRAM_VARS`). A test that is not told looks for the program itself, and takes the one that cargo
// built only where no file under crates/ is newer. A measured process that a test starts without
// LLVM_PROFILE_FILE writes its profile into the folder in which it runs, which may be there: every
// later test then built the program anew, with all that it needs, until its bound ended the build.
//
// Every process of the shard that was built with coverage writes a profile as it ends, one file for
// each process, and the report merges them all. A process that is killed while it writes its
// profile, as a test that ends a process at its end can do, leaves a file that cannot be read: the
// merge says "file header is corrupt". By default the merge then fails, and with it a shard whose
// tests all passed. The report is therefore asked to merge with `--failure-mode all`: the merge
// leaves out a profile that it cannot read, names it in a warning, and fails only where it can read
// none. The warnings of a report that passed are shown in the log of the job, each as it was
// written, and on GitHub as one annotation, so that no profile is left out unseen.
//
// Ends with the code of the step that failed, with 0 where both passed, and with 2 where it was
// called wrongly or cargo could not be started.
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { NONE } from "./crates.mjs";
import { isMain } from "./main.mjs";

export const REPORT = "target/lcov.info";
export const TESTED = "target/tested.json";

// The crate of the test kit, and the variables by which a test is told where a program of it is, each
// with the program (crates/hive-testkit/src/fake/args.rs and src/nodes/carrier/fake.rs).
const KIT = "hive-testkit";
export const PROGRAM_VARS = new Map([["HIVE_FAKE_HARNESS", "hive-fake-harness"], ["HIVE_FAKE_CARRIER_PROGRAM", "hive-fake-carrier"]]);

// Those variables, where the run builds the tests of the kit and so its programs, with cargo's target
// folder `target`: cargo-llvm-cov builds into a folder of its own below it. A run without the kit is
// told nothing, and neither is a variable set anew that the caller set.
export function programs(tested, target, env = process.env, windows = process.platform === "win32") {
  if (tested[0] !== "--workspace" && !tested.includes(KIT)) return {};
  const at = (program) => path.join(target, "llvm-cov-target", "debug", `${program}${windows ? ".exe" : ""}`);
  return Object.fromEntries([...PROGRAM_VARS].filter(([name]) => !env[name]).map(([name, program]) => [name, at(program)]));
}

// The words of the command line, read: `tested` is empty for the word `none` alone. Null where the
// script was called wrongly.
export function read(argv) {
  const [shard, of, ...words] = argv;
  const at = words.indexOf("--tests");
  const packages = at < 0 ? words : words.slice(0, at);
  const tests = at < 0 ? packages : words.slice(at + 1);
  const whole = /^[1-9]\d*$/;
  const crates = /^-p [A-Za-z0-9_-]+( -p [A-Za-z0-9_-]+)*$/;
  if (!whole.test(shard || "") || !whole.test(of || "") || Number(shard) > Number(of)) return null;
  const all = packages.join(" ") === "--workspace";
  if (!all && !crates.test(packages.join(" "))) return null;
  const none = at >= 0 && !all && tests.join(" ") === NONE;
  if (at >= 0 && !none && !crates.test(tests.join(" "))) return null;
  return { shard, of, packages, tested: none ? [] : tests };
}

// What a shard says that it tested: its slice, of how many, and the crates, `all` or their names.
export const testedOf = (shard, of, tested) => ({ slice: Number(shard), slices: Number(of), crates: tested[0] === "--workspace" ? "all" : tested.filter((word) => word !== "-p") });

// The two commands of cargo. `packages` are the words that choose the crates. The report takes no
// word for the whole workspace, which is what it writes without one.
export function commands(shard, of, packages, tested = packages) {
  return {
    tests: ["llvm-cov", "nextest", "--locked", "--no-tests=pass", "--partition", `slice:${shard}/${of}`, "--no-report", ...tested],
    report: ["llvm-cov", "report", "--lcov", "--output-path", REPORT, "--failure-mode", "all", ...packages.filter((word) => word !== "--workspace")],
  };
}

// Did the report fail for the one reason that is no failure? The words are those of llvm-cov.
export const nothingToMeasure = (stderr) => /\bno coverage data found\b/.test(stderr);

// The warnings in what the report wrote to its standard error, each line as it was written: those
// of the merge of the profiles name the profile that it left out, and why.
export const warnings = (stderr) => stderr.split(/\r?\n/).filter((line) => line.startsWith("warning: "));

// Runs the two steps. `run(argv, quiet)` starts cargo and returns its `status`, and with `quiet`
// also what it wrote to `stderr`, which is then not shown. Returns the code to end with, `empty`
// where the report is to be written empty, `stderr` where the report failed for good, and
// `warned` where a report that passed warned.
export function cover(shard, of, packages, run, tested = packages) {
  if (!tested.length) return { code: 0, empty: true };
  const { tests, report } = commands(shard, of, packages, tested);
  const ran = run(tests, false);
  if (ran.status !== 0) return { code: ran.status ?? 1 };
  const wrote = run(report, true);
  if (wrote.status === 0) {
    const warned = warnings(wrote.stderr || "");
    return warned.length ? { code: 0, warned } : { code: 0 };
  }
  if (nothingToMeasure(wrote.stderr || "")) return { code: 0, empty: true };
  return { code: wrote.status ?? 1, stderr: wrote.stderr || "" };
}

// What the log of the job says of the warnings of a report that passed. Each warning is written
// as a JSON string, so that the runner reads none of them as a command.
export function told(warned) {
  return [
    `The report warned ${warned.length === 1 ? "once" : `${warned.length} times`}. The merge of the profiles left out each profile that it could not read, as one whose process was killed while it wrote it, and measured the rest:`,
    ...warned.map((line) => `  ${JSON.stringify(line)}`),
  ];
}

// The one annotation of GitHub for those warnings, with the first of them. The runner reads a
// command on one line, so `%`, the carriage return and the line feed are escaped as it asks.
export function annotation(warned) {
  const escape = (text) => text.replaceAll("%", "%25").replaceAll("\r", "%0D").replaceAll("\n", "%0A");
  const more = warned.length > 1 ? ` The log of the job names the other ${warned.length - 1}.` : "";
  return `::warning title=The report of coverage warned::${escape(`The report of coverage warned ${warned.length === 1 ? "once" : `${warned.length} times`}, first: ${warned[0]}.${more}`)}`;
}

if (isMain(import.meta.url)) {
  const asked = read(process.argv.slice(2));
  if (!asked) {
    console.error("Usage: node tools/ci/cover.mjs <shard> <of> <--workspace | -p crate [-p crate ...]> [--tests <none | -p crate [-p crate ...]>]");
    process.exit(2);
  }
  const { shard, of, packages, tested } = asked;
  fs.rmSync(TESTED, { force: true });
  const cargo = (argv, options) => {
    const done = spawnSync("cargo", argv, { encoding: "utf8", ...options });
    if (done.error) {
      console.error(`cargo could not be started: ${done.error.message}`);
      process.exit(2);
    }
    return done;
  };
  let named = {};
  if (tested.length) {
    const metadata = cargo(["metadata", "--no-deps", "--format-version", "1"], { stdio: ["ignore", "pipe", "inherit"], maxBuffer: 1 << 28 });
    if (metadata.status !== 0) process.exit(metadata.status ?? 1);
    named = programs(tested, JSON.parse(metadata.stdout).target_directory);
  }
  const run = (argv, quiet) => cargo(argv, { stdio: ["ignore", "inherit", quiet ? "pipe" : "inherit"], env: { ...process.env, ...named } });
  const { code, empty, stderr, warned } = cover(shard, of, packages, run, tested);
  if (stderr) process.stderr.write(stderr);
  if (warned) {
    for (const line of told(warned)) console.log(line);
    if (process.env.GITHUB_ACTIONS === "true") console.log(annotation(warned));
  }
  if (empty) {
    fs.mkdirSync(path.dirname(REPORT), { recursive: true });
    fs.writeFileSync(REPORT, "");
    console.log(`${tested.length ? "The chosen crates hold no code to measure on this system." : "No chosen crate has its tests in this shard."} ${REPORT} is written empty.`);
  }
  if (code === 0) {
    fs.mkdirSync(path.dirname(TESTED), { recursive: true });
    fs.writeFileSync(TESTED, `${JSON.stringify(testedOf(shard, of, tested))}\n`);
  }
  process.exit(code);
}
