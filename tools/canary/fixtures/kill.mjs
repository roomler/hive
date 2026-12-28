// The end by force of a process that a test of the canary may have left running.

/**
 * Ends a process by SIGKILL, and takes it as ended where the system knows no such process
 * (`ESRCH`): a process that a test just saw running can end by itself before the signal is sent.
 * Every other error is thrown.
 * @param {number} pid
 */
export function killIfRunning(pid) {
  try {
    process.kill(pid, "SIGKILL");
  } catch (error) {
    if (/** @type {NodeJS.ErrnoException} */ (error).code !== "ESRCH") throw error;
  }
}
