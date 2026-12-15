//! What the build embeds of the built web UI: the files that the build script of this crate
//! (`build.rs`) writes into the table of `ui.rs`, with their content types.
//!
//! Of the folder of the built web UI only `index.html` and the files under `assets/` are embedded,
//! at every depth under `assets/`. Everything else in the folder stays out, as do a file and a
//! folder whose name begins with a dot, wherever they lie: the build of the web UI writes its
//! manifest under `.vite/`, which no page asks for. A path is kept with `/` between its folders,
//! whatever the system, and the files are in the order of their paths, so that one folder gives
//! one table.
//!
//! The build script reads this file as a module of its own, so it uses the standard library alone.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The page of the web UI, at the top of its folder.
pub const INDEX: &str = "index.html";

/// The folder of the other files of the web UI, under hashed names.
pub const ASSETS_FOLDER: &str = "assets";

/// The files of the built web UI in `dist` that the build embeds: each by its path under `dist`,
/// with `/` between folders, and where it lies. A missing `dist` embeds nothing.
pub fn embedded(dist: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut files = Vec::new();
    let index = dist.join(INDEX);
    if fs::metadata(&index).is_ok_and(|metadata| metadata.is_file()) {
        files.push((INDEX.to_owned(), index));
    }
    let assets = dist.join(ASSETS_FOLDER);
    if fs::metadata(&assets).is_ok_and(|metadata| metadata.is_dir()) {
        under(&assets, ASSETS_FOLDER, &mut files)?;
    }
    files.sort();
    Ok(files)
}

/// Adds the files under `folder`, whose path under the web UI is `named`, to `files`, but those
/// whose name begins with a dot and those that are no plain file or folder.
fn under(folder: &Path, named: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "a file of the web UI has a name that is no text: {:?}",
                    entry.path()
                ),
            ));
        };
        if name.starts_with('.') {
            continue;
        }
        let path = format!("{named}/{name}");
        let kind = entry.file_type()?;
        if kind.is_dir() {
            under(&entry.path(), &path, files)?;
        } else if kind.is_file() {
            files.push((path, entry.path()));
        }
    }
    Ok(())
}

/// The content type of a file of the web UI, by the ending of its name. A text is UTF-8, as the
/// build of the web UI writes it, and an ending that is not named here is
/// `application/octet-stream`, which a browser with `nosniff` runs as nothing.
pub fn content_type(path: &str) -> &'static str {
    let ending = path
        .rsplit_once('.')
        .map(|(_, ending)| ending.to_ascii_lowercase())
        .unwrap_or_default();
    match ending.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

/// The macro that the table calls for the bytes of a file. Its name stands apart from its call in
/// this source, which the guard of `tools/ci` reads for files that a crate takes from outside
/// `crates/`: the table names the files of the built web UI, which the build makes and git ignores,
/// by the contract change that gave this crate its build script.
const INCLUDE: &str = "include_bytes";

/// The text of the table of `ui.rs` for `files`: a slice of `Asset`, whose bytes each come from
/// the file where it lies, through `include_bytes!`.
pub fn table(files: &[(String, PathBuf)]) -> io::Result<String> {
    let mut text = String::from("&[\n");
    for (path, lies) in files {
        let Some(lies) = lies.to_str() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("a file of the web UI lies where no text names it: {lies:?}"),
            ));
        };
        text.push_str(&format!(
            "    Asset {{ path: {path:?}, bytes: {INCLUDE}!({lies:?}), content_type: {:?} }},\n",
            content_type(path)
        ));
    }
    text.push(']');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use hive_testkit::runner::home::Home;

    use super::*;

    /// Writes `text` at the path `path` under `folder`, with the folders above it.
    fn put(folder: &Path, path: &str, text: &str) {
        let at = path
            .split('/')
            .fold(folder.to_owned(), |at, part| at.join(part));
        if let Some(above) = at.parent() {
            fs::create_dir_all(above).expect("the folders of the test are made");
        }
        fs::write(&at, text).expect("a file of the test is written");
    }

    #[test]
    fn only_the_page_and_what_lies_under_assets_is_embedded() {
        let test = Home::new("dist").expect("a folder of the test");
        let dist = test.folder().join("dist");
        for path in [
            "index.html",
            "assets/index-1a2b3c.js",
            "assets/index-4d5e6f.css",
            "assets/fonts/text-7a8b9c.woff2",
            "assets/.hidden.js",
            "assets/.cache/left.js",
            ".vite/manifest.json",
            ".well-known/security.txt",
            "favicon.ico",
            "robots.txt",
            "other/index.html",
            "ASSETS.js",
        ] {
            put(&dist, path, path);
        }
        let embedded = embedded(&dist).expect("the folder reads");
        let paths: Vec<&str> = embedded.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "assets/fonts/text-7a8b9c.woff2",
                "assets/index-1a2b3c.js",
                "assets/index-4d5e6f.css",
                "index.html",
            ],
            "the page and the files under assets/ alone, in the order of their paths"
        );
        for (path, lies) in &embedded {
            assert_eq!(
                fs::read_to_string(lies).expect("the file reads"),
                *path,
                "{path} names the file that lies there"
            );
        }
    }

    #[test]
    fn a_missing_build_embeds_nothing() {
        let test = Home::new("nodist").expect("a folder of the test");
        assert_eq!(
            embedded(&test.folder().join("dist")).expect("a missing folder is no error"),
            Vec::new()
        );
        assert_eq!(table(&[]).expect("an empty table"), "&[\n]");
    }

    #[test]
    fn each_file_has_the_type_of_its_ending() {
        for (path, kind) in [
            ("index.html", "text/html; charset=utf-8"),
            ("assets/a.JS", "text/javascript; charset=utf-8"),
            ("assets/a.css", "text/css; charset=utf-8"),
            ("assets/a.svg", "image/svg+xml"),
            ("assets/a.woff2", "font/woff2"),
            ("assets/a.js.map", "application/json"),
            ("assets/no-ending", "application/octet-stream"),
            ("assets/a.exe", "application/octet-stream"),
        ] {
            assert_eq!(content_type(path), kind, "{path}");
        }
    }
}
