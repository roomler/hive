// The start of a process, which the stand-ins say beside its id, as Hive writes it into the record of a session
// (`crates/hive/src/daemon/launched/keeper.rs`, `start_of`): on Linux the ticks of
// `/proc/<id>/stat`, on Windows hundreds of nanoseconds since 1601, and on macOS microseconds since 1970. It
// is read here by another way than the canary reads it on Windows, and is its own code everywhere, so that a
// fault of the canary's reading is seen. `ps` of macOS says the second alone, so the microseconds are invented.
import { execFileSync } from "node:child_process";
import fs from "node:fs";

/**
 * The start of a process, "" of one that ended and that its parent did not ask for yet. Throws where there is none.
 * @param {number} id
 * @returns {string}
 */
export function startOf(id) {
  if (process.platform === "linux") {
    const fields = fs.readFileSync(`/proc/${id}/stat`, "utf8").split(") ").at(-1)?.split(" ") ?? [];
    return fields[0] === "Z" ? "" : (fields[19] ?? "");
  }
  if (process.platform === "win32") {
    const words = `$one = [Diagnostics.Process]::GetProcessById(${id}); $one.StartTime.ToUniversalTime().Subtract([DateTime]::new(1601, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)).Ticks`;
    return execFileSync("powershell", ["-NoProfile", "-NonInteractive", "-Command", words], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], windowsHide: true }).trim();
  }
  const said = execFileSync("ps", ["-o", "lstart=", "-p", String(id)], { encoding: "utf8", env: { ...process.env, LC_ALL: "C", TZ: "UTC0" } });
  return `${Date.parse(`${said.trim()} UTC`) * 1_000 + 123_456}`;
}

/** This process or another one as a line of a stand-in names it, where the test looks for it (`STAND_IN_STARTS=1`): Windows takes a while to say a start. */
export const named = (id = process.pid) => (process.env.STAND_IN_STARTS === "1" ? { id, start: startOf(id) } : undefined);
