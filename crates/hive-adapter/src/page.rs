//! The page of the harness, read from the repository, so that a test holds a closed list of this
//! crate to the table or the list of the page that names it.

/// The text of a section of `docs/concepts/harness.md`, by its heading of the second level, up to
/// the next.
pub(crate) fn section(heading: &str) -> String {
    let path =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/concepts/harness.md");
    let page = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n");
    let section = page
        .split(&format!("\n## {heading}\n"))
        .nth(1)
        .unwrap_or_else(|| panic!("the page of the harness has no section \"{heading}\""));
    section.split("\n## ").next().unwrap_or_default().to_owned()
}

/// The first cell of each row of the first table of a section, under its heading row.
pub(crate) fn first_cells(heading: &str) -> Vec<String> {
    rows(heading)
        .into_iter()
        .map(|cells| cells.into_iter().next().unwrap_or_default())
        .collect()
}

/// The cells of each row of the first table of a section, under its heading row.
pub(crate) fn rows(heading: &str) -> Vec<Vec<String>> {
    let section = section(heading);
    let table = section
        .split("\n\n")
        .find(|block| block.starts_with('|'))
        .unwrap_or_else(|| panic!("the section \"{heading}\" has no table"));
    table
        .lines()
        .skip(2)
        .map(|row| {
            row.trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().to_owned())
                .collect()
        })
        .collect()
}
