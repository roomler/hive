// Usage: node tools/ci/cover.mjs <shard> <of> <--workspace | -p crate [-p crate ...]>
//
// Runs the tests of one shard under nextest with line coverage measured, and writes the report to
// target/lcov.info. `just cover` calls it, and CI calls that.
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
import { isMain } from "./main.mjs";

export const REPORT = "target/lcov.info";

// The two commands of cargo. `packages` are the words that choose the crates. The report takes no
// word for the whole workspace, which is what it writes without one.
export function commands(shard, of, packages) {
  return {
    tests: ["llvm-cov", "nextest", "--locked", "--no-tests=pass", "--partition", `slice:${shard}/${of}`, "--no-report", ...packages],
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
export function cover(shard, of, packages, run) {
  const { tests, report } = commands(shard, of, packages);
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
  const [shard, of, ...packages] = process.argv.slice(2);
  const whole = /^[1-9]\d*$/;
  if (!whole.test(shard || "") || !whole.test(of || "") || Number(shard) > Number(of) || !/^(--workspace|-p [A-Za-z0-9_-]+( -p [A-Za-z0-9_-]+)*)$/.test(packages.join(" "))) {
    console.error("Usage: node tools/ci/cover.mjs <shard> <of> <--workspace | -p crate [-p crate ...]>");
    process.exit(2);
  }
  const run = (argv, quiet) => {
    const done = spawnSync("cargo", argv, { stdio: ["ignore", "inherit", quiet ? "pipe" : "inherit"], encoding: "utf8" });
    if (done.error) {
      console.error(`cargo could not be started: ${done.error.message}`);
      process.exit(2);
    }
    return done;
  };
  const { code, empty, stderr, warned } = cover(shard, of, packages, run);
  if (stderr) process.stderr.write(stderr);
  if (warned) {
    for (const line of told(warned)) console.log(line);
    if (process.env.GITHUB_ACTIONS === "true") console.log(annotation(warned));
  }
  if (empty) {
    fs.mkdirSync(path.dirname(REPORT), { recursive: true });
    fs.writeFileSync(REPORT, "");
    console.log(`The chosen crates hold no code to measure on this system. ${REPORT} is written empty.`);
  }
  process.exit(code);
}
