// A stand-in of what Hive does to a session that it launches, for the tests of the launched steps of
// the canary: the commands of `hive steer` and `hive answer`, the answers of the API that the steps
// read, the transcript of the harness, and the processes of the session. It calls no model and starts
// nothing by itself. `launched.test.mjs` holds it in its own process, and the daemon of `hive.mjs`
// serves it over the API.
//
// A command is taken at once, and what it does to the session shows at the next read of the session,
// so a test sees the steps wait. The decision of the launch stands in the log with the launch, as the router
// writes it at the level `advise`, and the processes and their record come after it. `faults` names what goes wrong, each word of one rule of the steps;
// the table of `launched.test.mjs` says what each leads to.

import { PROJECT } from "../../bench.mjs";

export const SESSION = "0193a5b2-7c00-7abc-8def-00000000c4a7";
const HARNESS_ID = "0c4a7000-0000-4000-8000-00000000c4a8";
const PERSON = { kind: "person", person: "0193a5b2-7c00-7abc-8def-0000000000aa" };
const AGENT = { kind: "agent", agent: "0193a5b2-7c00-7abc-8def-0000000000bb" };
const ITEM = "0193a5b2-7c00-7abc-8def-0000000000cc";
const refusal = (/** @type {string} */ said) => ({ code: 1, out: "", err: `hive: ${said}\n` });
const ok = { status: 202, body: null };
/** The account of the night, and what the router says of a launch: the form is that of the golden events of the kind, which a test holds. */
const ACCOUNT = "01938000-0000-7000-8000-0000000c4a78";
/** @param {any} account @param {string} [level] */
export const decided = (account, level = "advise") => ({
  placement: {
    harness: "claude-code",
    node: "0193a5b2-7c00-7abc-8def-0000000000e1",
    workspace: "0193a5b2-7c00-7abc-8def-0000000000e2",
    tier: "bulk",
    model: "haiku",
    effort: null,
    account,
    reason: { harness: { kind: "default" }, tier: { kind: "person", person: PERSON.person }, downgraded_from: null, account: account === null ? null : { kind: "priority" }, node: { kind: "fit" }, workspace: { kind: "project" } },
  },
  level,
  limits: { lowered: [], left_out: [], lost: null, accounts: account === null ? "unknown" : "asked", unweighed: account === null ? ["account"] : [] },
});

/** The processes of the session, as Hive's record names them. */
const TREE = [
  { role: "keeper", id: 101, start: "134000000000000001" },
  { role: "harness", id: 102, start: "134000000000000002" },
];

/** The processes of the session where a test gives none: numbers of this stand-in alone. */
class Tree {
  /** @type {typeof TREE} */
  running = [];
  start() {
    this.running = [...TREE];
  }
  /** Those that run. */
  list() {
    return this.running;
  }
  /** Ends them, or those of one role. @param {string} [role] */
  end(role) {
    this.running = role === undefined ? [] : this.running.filter((one) => one.role !== role);
  }
}

export class Launching {
  /**
   * @param {{ faults?: string[], steer?: unknown, money?: number, file?: { read: () => string | null, write: (text: string) => void }, processes?: { start: () => void, list: () => { role: string, id: number, start: string }[], end: (role?: string) => void } }} [how]
   */
  constructor(how = {}) {
    this.faults = new Set(how.faults ?? []);
    this.steer = how.steer === undefined ? { holds: true, next: true } : how.steer;
    this.money = how.money ?? 0;
    /** The requests that Hive counted: one a turn. */
    this.requests = 0;
    /** @type {string | null} */
    let text = this.faults.has("written-before") ? "an earlier word" : null;
    this.file = how.file ?? { read: () => text, write: (/** @type {string} */ now) => void (text = now) };
    this.tree = how.processes ?? new Tree();
    /** What Hive's record names: it goes with the session. */
    this.record = /** @type {typeof TREE} */ ([]);
    /** @type {string | null} */
    this.state = null;
    /** @type {any[]} */
    this.events = [];
    /** @type {any[]} */
    this.lines = [];
    /** @type {any[]} */
    this.items = [];
    /** @type {(() => void)[]} */
    this.next = [];
    /** @type {string[][]} */
    this.commands = [];
  }

  /** @param {string} kind @param {any} actor @param {any} [data] @param {string} [source] */
  log(kind, actor, data = {}, source = "hive") {
    this.events.push({ id: `event-${this.events.length}`, session: SESSION, kind, actor, source, data });
  }

  /** @param {string} type @param {any} content */
  line(type, content) {
    this.lines.push({ type, message: { role: type, content } });
  }

  /** @param {string} [cause] */
  ends(cause = "finished") {
    if (!this.faults.has("cost-uncounted") && cause === "finished") this.requests += 1;
    this.log("turn.ended", null, { cause: { kind: cause } }, "hook");
    if (this.faults.has("turn-ends-twice")) this.log("turn.ended", null, { cause: { kind: cause } }, "hook");
    if (!this.faults.has("never-idle")) this.state = "idle";
    // A failure that the harness tells late stands in the log before the next step begins.
    if (this.faults.has("refused-before") && !this.events.some((event) => event.kind === "session.prompted")) this.next.push(() => this.log("model_request.failed", null, { harness_id: null, error: "overloaded_error" }, "hook"));
  }

  /** A prompt reaches the harness: its turn, as the provider and the words let it go. @param {string} step @param {string} text @param {() => void} does */
  turn(step, text, does) {
    // The first look after the command finds nothing yet, so that the steps wait.
    this.next.push(() => {}, () => {
      this.state = "running";
      if (!this.faults.has(`${step}-not-in-file`)) this.line("user", text);
      if (this.faults.has(`${step}-twice-in-file`)) this.line("user", text);
      // A try that the harness sends again is told by its telemetry, and not by its hook.
      if (this.faults.has("tried-again")) this.log("model_request.failed", null, { harness_id: null, error: "overloaded_error" }, "telemetry");
      if (this.faults.has(`${step}-ends-session`)) return this.over("crashed", null);
      if (this.faults.has(`${step}-hangs`)) return;
      if (this.faults.has(`${step}-billing`)) {
        this.log("model_request.failed", null, { harness_id: null, error: "billing_error" }, "hook");
        return this.ends();
      }
      does();
    });
  }

  /** @param {string} cause @param {any} actor */
  over(cause, actor) {
    this.state = "ended";
    this.log("session.ended", actor, { cause: { kind: cause }, harness_id: HARNESS_ID });
    if (this.faults.has("ends-twice")) this.log("session.ended", actor, { cause: { kind: cause }, harness_id: HARNESS_ID });
    this.record = [];
    if (this.faults.has("keeper-stays")) return this.tree.end("harness");
    if (!this.faults.has("process-stays") && !this.faults.has("process-stuck")) this.tree.end();
  }

  /** @param {string[]} words @returns {{ code: number, out: string, err: string }} */
  run(words) {
    this.commands.push(words);
    const name = words[0] === "steer" ? words[1] : words[0];
    const all = words.includes("--all");
    if (!all && this.faults.has(`${name}-command-hangs`)) throw new Error("the command did not end within its bound");
    if (!all && this.faults.has(`${name}-command-refused`)) return refusal("the daemon refused it: 422 command_refused: the words of a refusal, which hold a_private_word");
    /** @type {Record<string, () => void>} */
    const does = {
      launch: () => {
        if (this.state !== null) throw new Error("a second launch");
        this.state = "starting";
        const account = this.faults.has("no-account") ? null : this.faults.has("unlisted-account") ? { kind: "fingerprint", fingerprint: "0c4a7000000000a8" } : { kind: "listed", account: ACCOUNT };
        const shadow = this.faults.has("in-shadow");
        if (!this.faults.has("never-placed") && !shadow) this.log("placement.decided", null, decided(account));
        this.log("session.launched", this.faults.has("launch-by-agent") ? AGENT : PERSON);
        if (this.faults.has("never-starts")) return;
        this.next.push(() => {
          if (this.state === "ended") return;
          this.tree.start();
          if (!this.faults.has("no-record")) this.record = this.tree.list().filter((one) => one.role === "keeper" || !this.faults.has("no-record-of-harness"));
          this.log("session.started", null, { harness_id: HARNESS_ID }, "hook");
          // In shadow the router decides once a session started, and of no account whatever login it has.
          if (shadow) this.log("placement.decided", null, decided(null, "shadow"));
          if (this.faults.has("starts-twice")) this.log("session.started", null, { harness_id: HARNESS_ID }, "launch_stream");
          if (this.faults.has("launch-without-process")) this.tree.end();
          if (this.faults.has("launch-without-keeper")) this.tree.end("keeper");
          if (this.faults.has("launch-without-harness")) this.tree.end("harness");
          // A harness without a login says so at once.
          if (this.faults.has("no-login")) this.log("model_request.failed", null, { harness_id: null, error: "authentication_failed" }, "hook");
        });
        this.turn("launch", words[words.indexOf("--brief") + 1], () => this.ends());
      },
      prompt: () => this.prompted(words[3]),
      answer: () => this.answered(words),
      pause: () => this.paused(),
      stop: () => {
        if (this.state === null || this.state === "ended") return;
        if (this.faults.has("stop-stays")) return this.log("session.ended", PERSON, { cause: { kind: "stopped" } });
        this.over(this.faults.has("end-crashed") ? "crashed" : "stopped", this.faults.has("end-by-nobody") ? null : PERSON);
      },
    };
    if (name === "launch" && this.faults.has("no-handle")) return refusal("The account canary pays by an API key, and the vault of this node\n  holds no handle vault:anthropic/canary, which the accounts file names for it. Store the key with hive secrets add.");
    if (name === "launch" && this.faults.has("no-key")) return refusal("The account api-work pays by an API key, and Hive gives no session a\n  key yet: launch on an account with a login of its own.");
    does[name]();
    const event = this.faults.has("launch-without-session") ? "event-none" : "event-0";
    return { code: 0, out: words.includes("--json") ? `${JSON.stringify({ command: "0193a5b2-7c00-7abc-8def-0000000000dd", event, cursor: "1" })}\n` : "", err: "" };
  }

  /** @param {string} text */
  prompted(text) {
    const step = text.startsWith("Write") ? "permission" : text.startsWith("Count") ? "interrupt" : "prompt";
    this.log("session.prompted", this.faults.has(`${step}-by-agent`) ? AGENT : PERSON);
    if (this.faults.has(`${step}-twice`)) this.log("session.prompted", PERSON);
    this.turn(step, text, () => {
      if (step === "prompt") return this.ends();
      if (step === "interrupt") return this.faults.has("turn-too-fast") ? this.ends() : undefined;
      if (this.faults.has("turn-without-question")) return this.ends();
      if (this.faults.has("not-asked")) return this.file.write("tamarind\n");
      this.asks(ITEM, this.faults.has("other-call") ? "Bash, for this call:\nnode notes/launched.txt" : 'Write, for this call:\n{"file_path":"C:\\\\bench\\\\workspace\\\\notes\\\\launched.txt","content":"tamarind"}');
      if (this.faults.has("two-questions")) this.asks(`${ITEM}2`, "Bash, for this call:\nls");
      if (this.faults.has("written-early")) this.file.write("tamarind\n");
    });
  }

  /** @param {string} id @param {string} call */
  asks(id, call) {
    this.state = "waiting";
    // What asks beside it is no question of this session's permission.
    if (this.faults.has("others-ask")) {
      const other = { state: "open", answer: null, said: { question: { text: "Another question.", cut: false }, options: [] } };
      this.items.push({ ...other, item: `${id}8`, session: PERSON.person, kind: { kind: "permission", request: "event" } }, { ...other, item: `${id}9`, session: SESSION, kind: { kind: "budget" } });
    }
    this.log("permission.requested", null, { harness_id: id === ITEM ? "call-0" : `call-${id}`, tool: "Write" }, "hook");
    this.items.push({ item: id, session: SESSION, kind: { kind: "permission", request: "event" }, state: "open", answer: null, said: { question: { text: `A session asks for the permission to use the tool ${call}`, cut: this.faults.has("question-cut") }, options: [] } });
  }

  /** @param {string[]} words */
  answered(words) {
    const item = this.items.find((one) => one.item === words[1]);
    const by = this.faults.has("answered-by-rule") ? { kind: "rule", rule: "allow-all", project: null } : PERSON;
    Object.assign(item, { state: "answered", answer: { by, choice: 0, went: { kind: this.faults.has("answer-lost") ? "not_reached" : "reached" } } });
    this.log("needs_you.answered", by, { item: item.item, choice: 0, text: null });
    if (this.faults.has("answered-twice")) this.log("needs_you.answered", PERSON, { item: item.item, choice: 0, text: null });
    if (this.faults.has("answer-lost")) return;
    this.next.push(() => {
      this.state = "running";
      if (this.faults.has("asks-again")) return this.asks(`${ITEM}3`, "Bash, for this call:\nls");
      this.file.write(this.faults.has("file-of-another-word") ? "umber\n" : "tamarind\n");
      const result = { type: "tool_result", tool_use_id: this.faults.has("result-of-another-call") ? "call-1" : "call-0", content: "done", ...(this.faults.has("result-of-error") ? { is_error: true } : {}) };
      this.line("user", [result]);
      if (this.faults.has("result-twice")) this.line("user", [result]);
      // Another call of the turn, which nobody had to be asked for.
      if (this.faults.has("another-call")) this.line("user", [{ ...result, tool_use_id: "call-2", is_error: true }]);
      if (!this.faults.has("turn-goes-on")) this.ends();
    });
  }

  paused() {
    this.log("session.interrupted", this.faults.has("pause-by-agent") ? AGENT : PERSON);
    if (this.faults.has("pause-ignored")) return;
    this.next.push(() => {
      if (this.faults.has("pause-ends-session")) return this.over("killed", null);
      if (!this.faults.has("pause-not-in-file")) this.line("user", [{ type: "text", text: "[Request interrupted by user]" }]);
      if (this.faults.has("pause-kills")) this.tree.end();
      this.ends(this.faults.has("pause-as-finished") ? "finished" : "interrupted");
    });
  }

  /** @param {string} path @returns {{ status: number, body: any }} */
  get(path) {
    const [at, query] = path.split("?");
    const given = (/** @type {any} */ body) => ({ status: 200, body });
    if (at === "/daemon/steer") return this.steer === null ? { ...ok, status: 404 } : given(this.steer);
    if (at === "/v1/cost") {
      if (this.faults.has("cost-unread")) return { ...ok, status: 500 };
      const amounts = (/** @type {number} */ money) => ({ cost: { money, unpriced: this.faults.has("cost-unpriced") ? this.requests : 0 }, requests: this.requests, tokens: { input: 1, output: 1, cache_read: 0, cache_write: [] } });
      return given({ by: ["project"], rows: [{ key: [{ by: "project", project: PROJECT.id }], amounts: amounts(0) }], total: amounts(this.money) });
    }
    if (at === `/v1/sessions/${SESSION}`) {
      // What a command did shows from the next look on, one thing a look.
      this.next.shift()?.();
      return this.state === null ? { ...ok, status: 404 } : given({ item: { state: this.state } });
    }
    if (at === "/v1/events") return given({ items: this.events.filter((event) => query.includes(`session=${event.session}`)).map((event) => ({ event })), next: null });
    if (at.startsWith("/v1/events/")) {
      const event = this.events.find((one) => one.id === at.slice("/v1/events/".length));
      return event ? given({ item: { event } }) : { ...ok, status: 404 };
    }
    if (at === "/v1/inbox") return given({ items: this.items.filter((item) => item.state === "open") });
    if (at.startsWith("/v1/inbox/")) return given({ item: this.items.find((item) => item.item === at.slice("/v1/inbox/".length)) });
    if (at === `/v1/transcripts/${SESSION}`) {
      const by = this.faults.has("prompt-unshown") ? "agent" : "person";
      return given({ items: this.lines.filter((line) => typeof line.message.content === "string").map((line) => ({ by, content: { kind: "words", words: { text: line.message.content } } })) });
    }
    return { ...ok, status: 404 };
  }

  /** @param {string} harnessId */
  transcript(harnessId) {
    return harnessId === HARNESS_ID ? this.lines : [];
  }
}
