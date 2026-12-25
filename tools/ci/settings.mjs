// Usage: node tools/ci/settings.mjs [--apply | --suspend | --resume]
//
// The settings of the repository that the checks stand on, written down here so that they can be
// read, reviewed and set again. Without an argument nothing is changed: each setting is read and
// held against what this file says, and the differences are listed. With --apply they are set.
// Setting them is the person's step, because it decides what may be merged.
//
//   actions      only GitHub's own actions and the two named below may run, each pinned to a commit
//   token        the token of a workflow may read and no more, unless the workflow asks, and no
//                workflow approves a pull request
//   forks        a workflow of a pull request from outside waits for approval
//   policy       `pull_request_target`, which GitHub blocks in a public repository unless a policy
//                allows it, is allowed for the workflow of the ownership check and for no other
//   label        `approved`, with which the person approves a contract-change ticket
//   merges       a pull request may be squashed and may not be rebased, and a squash takes its title
//                and its message from the commits of the pull request. The merge queue asks nobody
//                for a message, so a pull request of one commit lands with the message of that commit.
//                Auto-merge is off. With it a pull request can be set to be queued later, and the
//                forge does not say whether it holds the head until then. Without it the only way
//                into the queue is at a named head, now: tools/ci/genuine.mjs --queue does that
//   kept         a ruleset that is always on: the main branch is not deleted and not force-pushed
//   history      a ruleset that is always on: the branch nightly-history, on which the lanes of the
//                night keep their measures, is not deleted and not force-pushed
//   release      the environment in which a release is published, which only a run on a tag v* may
//                use, and no run on a branch
//   tags         a ruleset that is always on: a tag v*, from which a release is built and published,
//                is created, moved and deleted by a maintainer or an admin of the repository alone
//   queue        a ruleset with the merge queue and its required checks, `checks` and `ownership`
//
// The ruleset of the queue comes last, and in steps. A required check that cannot pass stops every
// merge, the one that would repair it included. So each required check waits for its own proof on
// the runners, and a proof is a run on the main branch. The ruleset is set once `ci.yml` has passed
// on a push to the main branch, and then requires `checks`. `ownership` joins it once `owners.yml`
// has passed on `pull_request_target`, and on `merge_group` in a queue of the main branch, which it
// does even while it is not required. Each --apply moves the repository as far as the proofs allow,
// names by its address the run that moved it a step, and says for each step that waits which proof
// it waits for. A required check that is set stays, whatever the proofs say later.
//
// --suspend switches the ruleset of the queue off and changes nothing else. It is the way out where
// the queue holds every change back. The rulesets that keep the main branch, the branch of the
// measures and the tags of a release stay on. After it, --apply sets everything else, leaves the
// queue switched off, says so and ends with 1. --resume does what --apply does and switches the
// queue on again. Where the forge refuses to switch the queue off, the last way out is by hand, on
// the Rules page of the repository.
//
// The lists of rulesets and of policies are read page by page, and only what this repository sets
// itself: a ruleset or a policy that an organisation lays over it is not this file's to change. The
// policies of an environment, which say the branches and the tags whose runs may use it, are read
// page by page as well.
//
// It asks the tracker through `gh`, as the person. Ends with 0 where nothing differs, with 1 where
// something does, a queue left switched off by --apply included, and with 2 where it could not ask,
// where the forge refused a change, or where it could not read the id of GitHub Actions, to which
// the required checks are bound. --suspend ends with 0 once the queue is off or there is none, and
// with 2 where it could not read the rules of the queue that it would send back or the forge
// refused to switch it off.
import { execFileSync } from "node:child_process";
import { APPROVED } from "./gate.mjs";
import { CHECK, WORKFLOW } from "./genuine.mjs";
import { isMain } from "./main.mjs";

export const REQUIRED = [CHECK, "checks"];
const CI = ".github/workflows/ci.yml";
// The queue tests up to eight groups at once, and up to five changes land together.
const QUEUE = { check_response_timeout_minutes: 60, grouping_strategy: "ALLGREEN", max_entries_to_build: 8, max_entries_to_merge: 5, merge_method: "SQUASH", min_entries_to_merge: 1, min_entries_to_merge_wait_minutes: 0 };
export const LABEL = { name: APPROVED, color: "1a7f37", description: "The person's approval of this contract change. No form and no workflow of this repository sets it." };
const onMainBranch = { ref_name: { include: ["~DEFAULT_BRANCH"], exclude: [] } };
// The branch on which the lanes of the night keep the measures of every night, one commit a night.
// Each performance budget is judged against the trend that it holds, so the branch only grows.
export const HISTORY = "nightly-history";
// A release is built from a tag of this pattern, and published in the environment of this name.
export const RELEASE = { environment: "release", tags: "v*" };
// The roles of the repository that may create, move and delete such a tag, by the ids that GitHub
// gives its roles in a ruleset: maintain is 2 and admin is 5, and write, which may push, is 4.
export const TAGGERS = [2, 5];

// What is wanted, in the order it is set. `app` is the id of GitHub Actions, which reports the
// checks, and `required` the checks that the merge queue requires.
export const wanted = (app, required = REQUIRED) => [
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
  { name: "label", label: true, body: LABEL },
  // The repository itself: a route from the root of the API, changed with PATCH.
  { name: "merges", route: "/repos/{owner}/{repo}", method: "PATCH", body: { allow_squash_merge: true, allow_rebase_merge: false, squash_merge_commit_title: "COMMIT_OR_PR_TITLE", squash_merge_commit_message: "COMMIT_MESSAGES", allow_auto_merge: false } },
  {
    name: "kept",
    list: "rulesets",
    key: null,
    body: { name: "The main branch is kept", target: "branch", enforcement: "active", bypass_actors: [], conditions: onMainBranch, rules: [{ type: "deletion" }, { type: "non_fast_forward" }] },
  },
  {
    name: "history",
    list: "rulesets",
    key: null,
    body: { name: "The history of the nights is kept", target: "branch", enforcement: "active", bypass_actors: [], conditions: { ref_name: { include: [`refs/heads/${HISTORY}`], exclude: [] } }, rules: [{ type: "deletion" }, { type: "non_fast_forward" }] },
  },
  // An environment, read and set with its policies. Its policy is of the custom kind, which names
  // each branch and tag whose runs may use it, and it names the tags of a release and nothing else.
  {
    name: "release",
    environment: RELEASE.environment,
    body: { deployment_branch_policy: { protected_branches: false, custom_branch_policies: true }, policies: [{ name: RELEASE.tags, type: "tag" }] },
  },
  {
    name: "tags",
    list: "rulesets",
    key: null,
    body: {
      name: "A release is tagged by a maintainer",
      target: "tag",
      enforcement: "active",
      bypass_actors: TAGGERS.map((actor_id) => ({ actor_id, actor_type: "RepositoryRole", bypass_mode: "always" })),
      conditions: { ref_name: { include: [`refs/tags/${RELEASE.tags}`], exclude: [] } },
      rules: [{ type: "creation" }, { type: "update" }, { type: "deletion" }],
    },
  },
  {
    name: "queue",
    list: "rulesets",
    key: null,
    staged: true,
    body: {
      name: "The merge queue",
      target: "branch",
      enforcement: "active",
      bypass_actors: [],
      conditions: onMainBranch,
      rules: [
        { type: "merge_queue", parameters: QUEUE },
        { type: "required_status_checks", parameters: { strict_required_status_checks_policy: false, required_status_checks: required.map((context) => ({ context, integration_id: app })) } },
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

// The checks that a ruleset as the forge holds it requires.
export const requiredIn = (ruleset) => (ruleset?.rules || []).filter((r) => r.type === "required_status_checks").flatMap((r) => (r.parameters?.required_status_checks || []).map((c) => c.context));

const named = (checks) => checks.map((c) => `\`${c}\``).join(" and ");

// How far the ruleset of the queue may go: { required, waits }. `required` is null where it waits
// as a whole, and else the checks it requires, in the order of REQUIRED. `waits` says what the
// next step waits for, or is empty. A check that `already` holds stays.
export function stageOf({ onMain, ciPush, ownersPR, ownersQueue, already = [] }) {
  if (!(onMain && ciPush) && !already.includes("checks")) {
    return { required: null, waits: `It waits: ${onMain ? "`checks` has not passed on a push to the main branch yet" : "the workflows are not on the main branch yet"}.` };
  }
  if ((ownersPR && ownersQueue) || already.includes(CHECK)) return { required: [...REQUIRED], waits: "" };
  const missing = [ownersPR ? null : "pull_request_target", ownersQueue ? null : "merge_group"].filter(Boolean);
  const yet = missing.length === 2 ? `has passed neither on ${missing[0]} nor on ${missing[1]} yet` : `has not passed on ${missing[0]} yet`;
  return { required: REQUIRED.filter((c) => c !== CHECK), waits: `\`${CHECK}\` waits: owners.yml ${yet}.` };
}

// The words of the forge in a refusal, as gh says them.
const wordsOf = (e) => {
  const lines = String(e?.stderr || e?.message || e).trim().split(/\r?\n/).filter((l) => l.trim());
  return (lines.filter((l) => l.startsWith("gh: ")).join(" ") || lines[0] || "no words").trim();
};

// Each list is read with a filter that leaves out what is laid over the repository from above, as
// GitHub names it for that list ("Get all repository rulesets", "List repository Actions policies").
const OWN = { rulesets: "includes_parents=false", "actions/policies": "has_parents=false" };
export const PAGE = 100;
// A guard against a forge that never answers with a short page.
const PAGES = 100;

// Reads the settings and, by `mode`, sets them ("apply"), switches the ruleset of the queue off
// ("suspend") or sets them and switches it on again ("resume"). `gh(method, route, body)` asks the
// forge, and throws an error with the text of the refusal as `stderr`. `say` is told each line as it
// happens, so that what was set before a refusal is not lost. A refused change is said, with the
// words of the forge, and ends the run. Returns the code to end with.
export function settle(mode, gh, say) {
  const read = (route) => {
    try {
      return gh("GET", route);
    } catch (e) {
      // The list of chosen actions answers with a conflict while every action is allowed.
      if (/\((HTTP 40[49]|Conflict|Not Found)\)/.test(String(e.stderr))) return null;
      throw e;
    }
  };
  // A list that the forge gives page by page, whole: the pages are read until one is short. Returns
  // null where the forge has no such list.
  const listed = (list, key) => {
    const all = [];
    for (let page = 1; page <= PAGES; page++) {
      const answer = read(`${list}?${[OWN[list], `per_page=${PAGE}`, `page=${page}`].filter(Boolean).join("&")}`);
      if (answer === null && page === 1) return null;
      const items = key ? answer?.[key] : answer;
      if (!Array.isArray(items)) throw Object.assign(new Error("no list"), { stderr: `The forge answered page ${page} of ${list} without a list.` });
      all.push(...items);
      if (items.length < PAGE) return all;
    }
    throw Object.assign(new Error("no end"), { stderr: `The forge answered more than ${PAGES} full pages of ${list}.` });
  };
  const foundIn = (item) => listed(item.list, item.key)?.find((x) => x.name === item.body.name) ?? null;
  // An environment as the forge holds it, with the policies that it names, or null where there is
  // none. An environment of another kind of policy names none.
  const policiesOf = (name) => `environments/${name}/deployment-branch-policies`;
  const environmentOf = (name) => {
    const environment = read(`environments/${name}`);
    if (environment === null) return null;
    return { ...environment, policies: environment.deployment_branch_policy?.custom_branch_policies ? (listed(policiesOf(name), "branch_policies") ?? []) : [] };
  };
  if (mode === "suspend") {
    const item = wanted(null).find((x) => x.staged);
    const { list, body } = item;
    const kept = wanted(null).find((x) => x.name === "kept").body.name;
    const found = foundIn(item);
    if (!found) say(`There is no ruleset named "${body.name}". No merge queue holds the main branch.`);
    else {
      // The ruleset goes back whole, as the forge holds it, with its enforcement changed. GitHub does
      // not say that a field left out of the request stays, and the required checks of a suspended
      // ruleset are what --resume reads back.
      const held = gh("GET", `${list}/${found.id}`);
      if (!Array.isArray(held?.rules) || held.rules.length === 0) {
        say(`The rules of the ruleset "${body.name}" could not be read, so it is left as it is. A request without them would take them away.`);
        return 2;
      }
      const rules = held.rules.map(({ type, parameters }) => (parameters === undefined ? { type } : { type, parameters }));
      try {
        gh("PUT", `${list}/${found.id}`, { name: held.name, target: held.target, enforcement: "disabled", bypass_actors: held.bypass_actors ?? [], conditions: held.conditions, rules });
      } catch (e) {
        say(`The forge refused to switch the ruleset "${body.name}" off: ${wordsOf(e)}.`);
        say(`The merge queue is still on. The last way out is by hand: on the page of the repository, Settings, Rules, Rulesets, the ruleset "${body.name}", enforcement Disabled.`);
        return 2;
      }
      say(`The ruleset "${body.name}" is switched off. The main branch is no longer held by the merge queue and its required checks. The ruleset "${kept}" stays on, so the main branch is still not deleted and not force-pushed.`);
      say(RESUME);
    }
    return 0;
  }
  // The required checks are bound to the app that reports them. Without its id they would be bound
  // to none, and any app could report them.
  const app = gh("GET", "/apps/github-actions")?.id;
  if (!Number.isInteger(app)) {
    say("The id of GitHub Actions could not be read from /apps/github-actions, so nothing is held or set. A required check that is bound to no app may be reported by any app.");
    return 2;
  }
  const all = wanted(app);
  const sets = mode === "apply" || mode === "resume";
  const main = gh("GET", "/repos/{owner}/{repo}").default_branch;
  // The newest successful runs of a workflow that fit, as the forge lists them.
  const runs = (file, query, count, fits) => (read(`actions/workflows/${file.split("/").pop()}/runs?${query}&status=success&per_page=${count}`)?.workflow_runs ?? []).filter(fits);
  const onMain = [WORKFLOW, CI].every((file) => read(`contents/${file}`) !== null);
  // A proof is a run on the main branch. A copy of ci.yml on another branch can run on a push there,
  // so the push is asked for with the branch. In the queue the workflow file is the entry's, and the
  // queue of the main branch builds on branches that start with gh-readonly-queue/<main branch>/.
  const proof = !onMain
    ? { checks: [], ownership: [] }
    : {
        checks: runs(CI, `event=push&branch=${encodeURIComponent(main)}`, 1, (r) => r.event === "push" && r.head_branch === main).slice(0, 1),
        ownership: [
          runs(WORKFLOW, "event=pull_request_target", 1, (r) => r.event === "pull_request_target")[0] ?? null,
          runs(WORKFLOW, "event=merge_group", 100, (r) => r.event === "merge_group" && String(r.head_branch).startsWith(`gh-readonly-queue/${main}/`))[0] ?? null,
        ],
      };
  const proofs = { onMain, ciPush: proof.checks.length > 0, ownersPR: !!proof.ownership[0], ownersQueue: !!proof.ownership[1] };
  let differs = 0;
  for (const item of all) {
    let there = null;
    let id = null;
    if (item.list) {
      // A list of rulesets names them only. The rules are read from the ruleset itself.
      id = foundIn(item)?.id ?? null;
      there = id === null ? null : read(`${item.list}/${id}`);
    } else if (item.label) there = read(`labels/${item.body.name}`);
    else if (item.environment) there = environmentOf(item.environment);
    else there = read(item.route);
    if (holds(there, item.body)) {
      say(`${item.name}: as wanted.`);
      continue;
    }
    differs++;
    // A change that the forge refuses ends the run: it is said with the words of the forge, and
    // nothing after it is set.
    let refused = null;
    const put = (body) => {
      try {
        if (item.list) gh(id === null ? "POST" : "PUT", id === null ? item.list : `${item.list}/${id}`, body);
        // A label is named by its route. Its body changes the colour and the description alone.
        else if (item.label) there === null ? gh("POST", "labels", body) : gh("PATCH", `labels/${encodeURIComponent(body.name)}`, { color: body.color, description: body.description });
        // An environment is made or changed with its kind of policy, and then names the wanted
        // policies and no other: a policy that it names besides is taken away, and one that it lacks
        // is made.
        else if (item.environment) {
          gh("PUT", `environments/${item.environment}`, { deployment_branch_policy: body.deployment_branch_policy });
          const has = listed(policiesOf(item.environment), "branch_policies") ?? [];
          for (const p of has) if (!body.policies.some((w) => w.name === p.name && w.type === p.type)) gh("DELETE", `${policiesOf(item.environment)}/${p.id}`);
          for (const w of body.policies) if (!has.some((p) => p.name === w.name && p.type === w.type)) gh("POST", policiesOf(item.environment), w);
        }
        else gh(item.method || "PUT", item.route, body);
        return true;
      } catch (e) {
        refused = `${item.name}: refused. The forge did not take the change: ${wordsOf(e)}. Nothing after it is set.`;
        return false;
      }
    };
    const stop = () => {
      say(refused);
      return 2;
    };
    const suspended = item.staged && there !== null && there.enforcement === "disabled";
    const now = there === null ? "It is not set." : suspended ? `It is switched off. ${RESUME}` : there.enforcement === "disabled" ? "It is switched off." : item.staged && requiredIn(there).length ? `It requires ${named(requiredIn(there))}.` : "It is set otherwise.";
    if (!item.staged) {
      if (!sets) say(`${item.name}: differs. ${now}`);
      else {
        if (!put(item.body)) return stop();
        say(`${item.name}: set.`);
        differs--;
      }
      continue;
    }
    // The ruleset of the queue goes as far as the proofs allow.
    const already = there === null ? [] : requiredIn(there);
    const stage = stageOf({ ...proofs, already: there === null ? [] : requiredIn(there) });
    const waits = stage.waits ? ` ${stage.waits}` : "";
    const want = stage.required && wanted(app, stage.required).find((x) => x.staged).body;
    // The runs on which the checks rest that this step adds.
    const added = (stage.required || []).filter((c) => !already.includes(c));
    const on = [...new Set(added.flatMap((c) => proof[c] || []).filter(Boolean).map((r) => r.html_url))];
    const rests = on.length ? ` It rests on the ${on.length === 1 ? "run" : "runs"} ${on.join(" and ")}.` : "";
    if (!sets) say(`${item.name}: differs. ${now}${waits}`);
    else if (mode === "apply" && suspended) say(`${item.name}: switched off, and left so. The main branch is not held by the merge queue and its required checks. ${RESUME}`);
    else if (!want) say(`${item.name}: not set.${waits} A required check that cannot pass would stop every merge, the one that repairs it included. Run this again after that.`);
    else if (holds(there, want)) say(`${item.name}: set as far as the proofs allow, with ${named(stage.required)} alone.${waits} Run this again after that.`);
    else {
      if (!put(want)) return stop();
      if (stage.waits) say(`${item.name}: set, with ${named(stage.required)} alone.${rests}${waits} Run this again after that.`);
      else {
        say(`${item.name}: set, with ${named(stage.required)}.${rests}`);
        differs--;
      }
    }
  }
  say("");
  say(differs ? `${differs} ${differs === 1 ? "setting differs" : "settings differ"} from what tools/ci/settings.mjs says.${sets ? "" : " `node tools/ci/settings.mjs --apply` sets them, and that is the person's step."}` : "Every setting is as tools/ci/settings.mjs says.");
  return differs ? 1 : 0;
}

const RESUME = "`node tools/ci/settings.mjs --resume` switches the queue on again. `--apply` leaves it switched off.";

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2);
  if (args.length > 1 || args.some((a) => !["--apply", "--suspend", "--resume"].includes(a))) {
    console.error("Usage: node tools/ci/settings.mjs [--apply | --suspend | --resume]");
    process.exit(2);
  }
  // gh fills {owner} and {repo} from the repository of the current folder, also in a route that
  // starts at the root of the API.
  const gh = (method, route, body) => {
    const argv = ["api", "-X", method, route.startsWith("/") ? route.slice(1) : `repos/{owner}/{repo}/${route}`, ...(body ? ["--input", "-"] : [])];
    const out = execFileSync("gh", argv, { input: body ? JSON.stringify(body) : "", encoding: "utf8", maxBuffer: 1 << 26, stdio: ["pipe", "pipe", "pipe"] });
    return out.trim() ? JSON.parse(out) : null;
  };
  try {
    process.exit(settle((args[0] || "").slice(2), gh, (line) => console.log(line)));
  } catch (e) {
    console.error(`The tracker could not be asked: ${String(e.stderr || e.message).trim().split(/\r?\n/).slice(-1)[0]}`);
    process.exit(2);
  }
}
