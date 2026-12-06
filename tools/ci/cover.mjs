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
    report: ["llvm-cov", "report", "--lcov", "--output-path", REPORT, ...packages.filter((word) => word !== "--workspace")],
  };
}

// Did the report fail for the one reason that is no failure? The words are those of llvm-cov.
export const nothingToMeasure = (stderr) => /\bno coverage data found\b/.test(stderr);

// Runs the two steps. `run(argv, quiet)` starts cargo and returns its `status`, and with `quiet`
// also what it wrote to `stderr`, which is then not shown. Returns the code to end with, `empty`
// where the report is to be written empty, and `stderr` where the report failed for good.
export function cover(shard, of, packages, run) {
  const { tests, report } = commands(shard, of, packages);
  const ran = run(tests, false);
  if (ran.status !== 0) return { code: ran.status ?? 1 };
  const wrote = run(report, true);
  if (wrote.status === 0) return { code: 0 };
  if (nothingToMeasure(wrote.stderr || "")) return { code: 0, empty: true };
  return { code: wrote.status ?? 1, stderr: wrote.stderr || "" };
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
  const { code, empty, stderr } = cover(shard, of, packages, run);
  if (stderr) process.stderr.write(stderr);
  if (empty) {
    fs.mkdirSync(path.dirname(REPORT), { recursive: true });
    fs.writeFileSync(REPORT, "");
    console.log(`The chosen crates hold no code to measure on this system. ${REPORT} is written empty.`);
  }
  process.exit(code);
}
