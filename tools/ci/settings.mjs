// Usage: node tools/ci/settings.mjs [--apply]
//
// The settings of the repository that the checks stand on, written down here so that they can be
// read, reviewed and set again. Without --apply nothing is changed: each setting is read and held
// against what this file says, and the differences are listed. With --apply they are set. Setting
// them is the person's step, because it decides what may be merged.
//
//   actions      only GitHub's own actions and the two named below may run, each pinned to a commit
//   token        the token of a workflow may read and no more, unless the workflow asks, and no
//                workflow approves a pull request
//   forks        a workflow of a pull request from outside waits for approval
//   policy       `pull_request_target`, which GitHub blocks in a public repository unless a policy
//                allows it, is allowed for the workflow of the ownership check and for no other
//   ruleset      the main branch is changed through the merge queue alone, and the queue requires
//                the two checks: `ownership` and `checks`
//
// The ruleset is not set before both workflows are on the main branch, because a required check
// that nothing reports would stop every merge. It asks the tracker through `gh`, as the person.
// Ends with 0 where nothing differs, with 1 where something does, with 2 where it could not ask.
import { execFileSync } from "node:child_process";
import { CHECK, WORKFLOW } from "./genuine.mjs";
import { isMain } from "./main.mjs";

export const REQUIRED = [CHECK, "checks"];
const QUEUE = { check_response_timeout_minutes: 60, grouping_strategy: "ALLGREEN", max_entries_to_build: 5, max_entries_to_merge: 5, merge_method: "SQUASH", min_entries_to_merge: 1, min_entries_to_merge_wait_minutes: 0 };

// What is wanted, in the order it is set. `app` is the id of GitHub Actions, which reports the checks.
export const wanted = (app) => [
  { name: "actions", route: "actions/permissions", body: { enabled: true, allowed_actions: "selected", sha_pinning_required: true } },
  { name: "actions, the list", route: "actions/permissions/selected-actions", body: { github_owned_allowed: true, verified_allowed: false, patterns_allowed: ["Swatinem/rust-cache@*", "taiki-e/install-action@*"] } },
  { name: "token", route: "actions/permissions/workflow", body: { default_workflow_permissions: "read", can_approve_pull_request_reviews: false } },
  { name: "forks", route: "actions/permissions/fork-pr-contributor-approval", body: { approval_policy: "all_external_contributors" } },
  {
    name: "policy",
    list: "actions/policies",
    key: "policies",
    body: { name: "The ownership check may run on pull_request_target", enforcement: "active", conditions: { workflow_path: { include: [WORKFLOW], exclude: [] } }, rules: [{ type: "restrict_action_events", parameters: { allowed_events: ["pull_request_target", "merge_group"] } }] },
  },
  {
    name: "ruleset",
    list: "rulesets",
    key: null,
    needsWorkflows: true,
    body: {
      name: "The main branch",
      target: "branch",
      enforcement: "active",
      bypass_actors: [],
      conditions: { ref_name: { include: ["~DEFAULT_BRANCH"], exclude: [] } },
      rules: [
        { type: "deletion" },
        { type: "non_fast_forward" },
        { type: "merge_queue", parameters: QUEUE },
        { type: "required_status_checks", parameters: { strict_required_status_checks_policy: false, required_status_checks: REQUIRED.map((context) => ({ context, integration_id: app })) } },
      ],
    },
  },
];

// Does what is there hold everything that is wanted? What the forge adds on its own, an id or a
// date, is no difference. A list is compared as a whole, without regard to its order.
export function holds(there, want) {
  if (Array.isArray(want)) {
    if (!Array.isArray(there) || there.length !== want.length) return false;
    const used = there.map(() => false);
    return want.every((w) => {
      const at = there.findIndex((x, i) => !used[i] && holds(x, w));
      if (at >= 0) used[at] = true;
      return at >= 0;
    });
  }
  if (want && typeof want === "object") return !!there && typeof there === "object" && Object.keys(want).every((k) => holds(there[k], want[k]));
  return there === want;
}

if (isMain(import.meta.url)) {
  const apply = process.argv.includes("--apply");
  if (process.argv.slice(2).some((a) => a !== "--apply")) {
    console.error("Usage: node tools/ci/settings.mjs [--apply]");
    process.exit(2);
  }
  const gh = (method, route, body) => {
    const argv = ["api", "-X", method, route.startsWith("/") ? route.slice(1) : `repos/{owner}/{repo}/${route}`, ...(body ? ["--input", "-"] : [])];
    const out = execFileSync("gh", argv, { input: body ? JSON.stringify(body) : "", encoding: "utf8", maxBuffer: 1 << 26, stdio: ["pipe", "pipe", "pipe"] });
    return out.trim() ? JSON.parse(out) : null;
  };
  const read = (route) => {
    try {
      return gh("GET", route);
    } catch (e) {
      // The list of chosen actions answers with a conflict while every action is allowed.
      if (/\((HTTP 40[49]|Conflict|Not Found)\)/.test(String(e.stderr))) return null;
      throw e;
    }
  };
  let differs = 0;
  try {
    const onMain = [WORKFLOW, ".github/workflows/ci.yml"].every((file) => read(`contents/${file}`) !== null);
    for (const item of wanted(gh("GET", "/apps/github-actions").id)) {
      let there = null;
      let id = null;
      if (item.list) {
        const all = read(item.list);
        const found = (item.key ? all?.[item.key] : all)?.find((x) => x.name === item.body.name);
        // A list of rulesets names them only. The rules are read from the ruleset itself.
        id = found?.id ?? null;
        there = id === null ? null : read(`${item.list}/${id}`);
      } else there = read(item.route);
      if (holds(there, item.body)) {
        console.log(`${item.name}: as wanted.`);
        continue;
      }
      differs++;
      if (!apply) console.log(`${item.name}: differs. ${there === null ? "It is not set." : "It is set otherwise."}`);
      else if (item.needsWorkflows && !onMain) console.log(`${item.name}: not set. The workflows are not on the main branch yet, and a required check that nothing reports would stop every merge. Run this again after they are merged.`);
      else {
        if (item.list) gh(id === null ? "POST" : "PUT", id === null ? item.list : `${item.list}/${id}`, item.body);
        else gh("PUT", item.route, item.body);
        console.log(`${item.name}: set.`);
        differs--;
      }
    }
  } catch (e) {
    console.error(`The tracker could not be asked: ${String(e.stderr || e.message).trim().split(/\r?\n/).slice(-1)[0]}`);
    process.exit(2);
  }
  console.log(differs ? `\n${differs} ${differs === 1 ? "setting differs" : "settings differ"} from what tools/ci/settings.mjs says.${apply ? "" : " `node tools/ci/settings.mjs --apply` sets them, and that is the person's step."}` : "\nEvery setting is as tools/ci/settings.mjs says.");
  process.exit(differs ? 1 : 0);
}
