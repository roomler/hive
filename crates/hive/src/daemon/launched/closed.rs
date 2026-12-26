//! The folders of a test in which a session is launched, closed above ([`above`]).
//!
//! What a launch brings is looked for in the folders above its workspace too
//! ([`hive_claude::launch::brings`]). The folder of a test lies in the temporary folder of the user, which may lie
//! in their home folder. So the search of a test that is not closed goes on into the real files of whoever runs
//! it, and its result depends on them.
//!
//! The tests of the crate use it, and so do those under `tests/`, which name this file by its path.

use std::fs;
use std::path::Path;

/// The file of servers of a folder.
const SERVERS: &str = ".mcp.json";

/// Closes the folder `top` of a test, which holds its workspaces and lies in another folder of the test. It
/// becomes the root of a checkout, at which the search for `.claude` ends. Right above it stands an agent that a
/// launch would need a yes for, so a search that does not end there turns each launch of the test into a
/// refusal.
///
/// # Panics
///
/// Where a folder above holds a `.mcp.json`. The search for that file has no end, so nothing is launched then.
pub fn above(top: &Path) {
    fs::create_dir_all(top.join(".git")).expect("the root of a checkout");
    let test = top.parent().expect("the folder of the test");
    let agents = test.join(".claude").join("agents");
    fs::create_dir_all(&agents).expect("the folder above");
    fs::write(agents.join("above.md"), "---\nhooks: 1\n---\n").expect("an agent above");
    let test = fs::canonicalize(test).expect("the folder of the test");
    let mut above = test.ancestors();
    let holds = above.find(|folder| fs::symlink_metadata(folder.join(SERVERS)).is_ok());
    assert!(
        holds.is_none(),
        "a test that launches would read {SERVERS} of a folder that is not its own: run it with a temporary folder that has none above it"
    );
}
