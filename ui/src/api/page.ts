// The document of the page as the daemon hands it out now. It names the entry file of the page by the digest of what the
// file holds, and that file names every part that loads later, so a build with any other part has a document that names
// another entry. The version that the daemon says of itself is the same for every build between two releases.

/** The document as the daemon hands it out now, or `null` where no daemon does, as while it reads its store. */
export async function documentNow(send: (target: string, init: RequestInit) => Promise<Response> = (target, init) => fetch(target, init)): Promise<string | null> {
  try {
    const answer = await send("/", { credentials: "omit", cache: "no-store", redirect: "error", referrerPolicy: "no-referrer" });
    return answer.ok ? await answer.text() : null;
  } catch {
    return null;
  }
}
