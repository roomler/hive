// What the shell gives every tab: the client of the API, the live stream, the clock, the
// installation, the project tree, the chosen projects, and where within the tab the address is,
// with the move to another place within it. A tab takes it with `useShell()` and keeps nothing of
// its own that the shell has.

import { type ComputedRef, inject, type InjectionKey, type Ref } from "vue";

import type { Api } from "../api/client.ts";
import type { Installation, ProjectId, ProjectView } from "../api/generated.ts";
import type { PageClock } from "./clock.ts";
import type { LiveHub } from "./live/store.ts";

/** What the shell gives a tab. */
export interface Shell {
  api: Api;
  live: LiveHub;
  clock: PageClock;
  /** `GET /v1/installation`, asked once when the door opens. */
  installation: Ref<Installation>;
  /** The project tree, unnarrowed, in the order of the tree. */
  projects: Ref<ProjectView[]>;
  /** The chosen projects, as the address says them, or `null` for every project. It stays the same
   * value while its ids stay, as on a move within the tab, so that a watch of it runs only on a
   * change of projects. */
  chosen: Ref<ProjectId[] | null>;
  /** Where within the tab the address is (`Address.within` of [`./address.ts`]), empty where it
   * names nothing. It stays the same value while its names stay, as on a change of projects, so
   * that a watch of it runs only on a move within the tab: the tab's own, Back or Forward. */
  within: ComputedRef<readonly string[]>;
  /** Goes to another place within the tab that is shown, as a new entry of the history or in the
   * place of the current one, with the projects as they are. A tab calls it only while it is
   * shown: the shell cannot tell which tab calls, so a late call, as on an answer that comes after
   * the person went to another tab, writes its names onto the address of the tab that is shown.
   * A name is never empty, `.` or `..` (`toWithin` of [`./address.ts`]). */
  goWithin(within: readonly string[], replace?: boolean): void;
}

/** The key under which the shell provides itself. */
export const SHELL: InjectionKey<Shell> = Symbol("shell");

/** The shell, in a component under it. */
export function useShell(): Shell {
  const shell = inject(SHELL);
  if (shell === undefined) throw new Error("useShell() outside the shell");
  return shell;
}
