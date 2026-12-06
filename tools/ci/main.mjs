// Is a module the program that Node was started with, or was it loaded by another module, as a
// test loads it?
//
// The two paths are compared as the system resolves them, and not as text. Node names a module by
// its real path, while the command line may reach the same file through a link, as every path of
// the temporary folder of macOS does, or through a short name on Windows. Compared as text, such a
// start looks like a load, and the script would do nothing and end with success. For a check that
// is the worst answer there is, so a path that cannot be resolved is an error and no quiet "no".
import fs from "node:fs";
import { fileURLToPath } from "node:url";

export const isMain = (url) => process.argv[1] !== undefined && fs.realpathSync.native(process.argv[1]) === fs.realpathSync.native(fileURLToPath(url));
