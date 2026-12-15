//! The build script of the binary: it embeds the built web UI (the module doc of
//! `src/daemon/ui.rs`).
//!
//! It reads the folder that `HIVE_UI_DIST` names, or else `ui/dist` of the repository, and writes
//! the table of its files, which `src/daemon/assets.rs` chooses, into `ui.rs` of `OUT_DIR`. A
//! missing folder gives an empty table, and the daemon then says that the build holds no web UI.
//!
//! Cargo runs the script again when the variable changes, or a file under the folder. A folder that
//! is missing is watched through the folder above it, since a path that is missing makes Cargo run
//! the script, and build the crate, again at every build. The text is written only where it
//! changed, so a run that finds the same files builds nothing.

#[path = "src/daemon/assets.rs"]
mod assets;

use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;

/// The variable that names the folder of the built web UI.
const DIST_VAR: &str = "HIVE_UI_DIST";

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/daemon/assets.rs");
    println!("cargo::rerun-if-env-changed={DIST_VAR}");
    let manifest = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR")
            .ok_or_else(|| io::Error::other("cargo names no folder of the manifest"))?,
    );
    let dist = env::var_os(DIST_VAR)
        .filter(|named| !named.is_empty())
        .map_or_else(
            || manifest.join("..").join("..").join("ui").join("dist"),
            PathBuf::from,
        );
    let watched = if dist.exists() {
        Some(dist.clone())
    } else {
        dist.parent()
            .filter(|above| above.exists())
            .map(PathBuf::from)
    };
    if let Some(watched) = watched.as_ref().and_then(|watched| watched.to_str()) {
        println!("cargo::rerun-if-changed={watched}");
    }
    let text = assets::table(&assets::embedded(&dist)?)?;
    let out = PathBuf::from(
        env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("cargo names no OUT_DIR"))?,
    )
    .join("ui.rs");
    if fs::read_to_string(&out).ok().as_deref() != Some(text.as_str()) {
        fs::write(&out, text)?;
    }
    Ok(())
}
