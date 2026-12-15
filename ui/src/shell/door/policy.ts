// The content security policy of the page. The daemon sends it as a header with every page
// (B14), and the build writes it into `index.html` as well, so that a page that is served some
// other way, the preview of the tests among them, keeps it. A policy in the page cannot say
// `frame-ancestors`, which the header says alone.
//
// The page loads its scripts, its styles and its images from its own origin, connects to its own
// origin alone, and holds no inline script, no inline style, no form and no frame. So nothing it
// loads comes from elsewhere, and nothing it reads leaves the machine.
//
// The words of the policy have one home, a constant of the daemon (D3). This one is their copy for
// the build, and a test of the join with the daemon holds the two equal. The check of the build
// holds `index.html` to `PAGE_POLICY` (`tests/shell/budget.ts`).

/** The policy as the daemon sends it. */
export const POLICY =
  "default-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

/** The policy as the page holds it: the same, without what only a header can say. */
export const PAGE_POLICY = POLICY.split("; ")
  .filter((directive) => !directive.startsWith("frame-ancestors"))
  .join("; ");

/** The addresses that the build may hold as names and never fetches: the namespaces of SVG,
 * MathML and XLink, and the page of the error codes of Vue, which a message of its runtime names.
 * The check of the build (`tests/shell/budget.ts`) refuses every other address. They stand here
 * and not beside the check, since every file under `ui/tests/` is a fixture, which names no
 * address of the web. */
export const NAMES_IN_BUILD: readonly string[] = [
  "http://www.w3.org/2000/svg",
  "http://www.w3.org/1998/Math/MathML",
  "http://www.w3.org/1999/xlink",
  "https://vuejs.org/error-reference/",
];
