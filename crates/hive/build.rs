//! The build script of the binary: it embeds the built web UI (the module doc of
//! `src/daemon/ui.rs`) and, on Windows, the application manifest of the program ([`MANIFEST`]).
//!
//! **The web UI.** It reads the folder that `HIVE_UI_DIST` names, or else `ui/dist` of the repository, and writes
//! the table of its files, which `src/daemon/assets.rs` chooses, into `ui.rs` of `OUT_DIR`. A
//! missing folder gives an empty table, and the daemon then says that the build holds no web UI.
//!
//! Cargo runs the script again when the variable changes, or a file under the folder. A folder that
//! is missing is watched through the folder above it, since a path that is missing makes Cargo run
//! the script, and build the crate, again at every build. The text is written only where it
//! changed, so a run that finds the same files builds nothing.
//!
//! **The manifest.** It writes the text into `hive.manifest` of `OUT_DIR`, and the linker of
//! Visual C++ embeds it in the binary, and in no test. The linker is told to add no lines of its
//! own on the elevation (`/MANIFESTUAC:NO`), so the manifest is the text here and nothing else. A
//! build for another system, or for the GNU toolchain of Windows, gets none and is as it was.

#[path = "src/daemon/assets.rs"]
mod assets;

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The variable that names the folder of the built web UI.
const DIST_VAR: &str = "HIVE_UI_DIST";

/// The application manifest of `hive.exe`.
///
/// The console allocation policy `detached` keeps Windows from making a console for the program
/// where it is started without one, as the Task Scheduler starts it at logon, so no window shows
/// (`src/daemon/install/windows.rs`). In the console of a shell, and under `CREATE_NO_WINDOW`, the
/// program has a console as before. Windows reads the policy from Windows 11 24H2 and Windows
/// Server 2025 on, and passes over it before.
///
/// The heap type `SegmentHeap` has Windows give the program the heap that gives the pages back in
/// which nothing lives any more. The heap that a program gets without it keeps them: of 1.8 GB of
/// small blocks, of which one in 200 was still held, it kept 1.7 GB, whatever it was asked, where
/// the segment heap kept 0.2 (`src/daemon/memory.rs`, On Windows). Windows reads the heap type from
/// Windows 10 version 2004 and Windows Server 2022 on, and passes over it before.
///
/// The level `asInvoker` asks for no elevation, as a program without a manifest asks for none. The
/// manifest names nothing else, so the code page, the long paths, the awareness of the resolution
/// and the version of Windows that the program sees stay as they are without one.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <consoleAllocationPolicy xmlns="http://schemas.microsoft.com/SMI/2024/WindowsSettings">detached</consoleAllocationPolicy>
      <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
    </windowsSettings>
  </application>
</assembly>
"#;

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
    );
    write_changed(&out.join("ui.rs"), &text)?;
    embed_manifest(&out)
}

/// Writes `text` into `file` where the file does not hold it already.
fn write_changed(file: &Path, text: &str) -> io::Result<()> {
    if fs::read_to_string(file).ok().as_deref() == Some(text) {
        return Ok(());
    }
    fs::write(file, text)
}

/// Has the linker embed [`MANIFEST`] in the binary, where the build is for Windows with the
/// linker of Visual C++.
fn embed_manifest(out: &Path) -> io::Result<()> {
    let target = |name: &str| env::var(name).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") != "windows" || target("CARGO_CFG_TARGET_ENV") != "msvc" {
        return Ok(());
    }
    let file = out.join("hive.manifest");
    write_changed(&file, MANIFEST)?;
    println!("cargo::rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo::rustc-link-arg-bins=/MANIFESTUAC:NO");
    println!(
        "cargo::rustc-link-arg-bins=/MANIFESTINPUT:{}",
        file.display()
    );
    Ok(())
}
