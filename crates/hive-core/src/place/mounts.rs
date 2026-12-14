//! The mount table of a Linux node, as the text of `/proc/self/mountinfo` gives it.
//!
//! A bind mount shows a folder of a file system at a second place, and a container is often made
//! of them: one folder of the node can stand at `/workspace` and at `/src/shop` at once, and no
//! link joins the two. The table says, for each mount point, which file system it shows and which
//! folder of that file system is its root. So a folder below a mount point has a source: the
//! device of its file system, and the folder of that file system that it is. Two spellings with
//! one source are one folder.
//!
//! Each line of the table is `id parent major:minor root point options [fields] - type source
//! options`, with a space, a tab, a line feed and a backslash in a path written as `\040`, `\011`,
//! `\012` and `\134` (`proc(5)`). A line that does not read so is left out: one whose ids are no
//! numbers, whose device is not `major:minor`, whose root or point is not absolute, or that has no
//! `-` after its options, with the type and the source after it.

/// One mount point: the file system that it shows, by its device, and the folder of that file
/// system that stands at the point.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Mount {
    /// The device of the file system, `major:minor`.
    pub device: String,
    /// The folder of the file system that stands at the point, from its root: `/` for a whole file
    /// system, and the folder that was bound for a bind mount.
    pub root: String,
    /// The mount point.
    pub point: String,
}

/// The mount points of a node.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Mounts {
    mounts: Vec<Mount>,
}

impl Mounts {
    /// The mount points of a table, in its order. A line that does not read is left out.
    pub fn read(table: &str) -> Self {
        Self {
            mounts: table.lines().filter_map(mount).collect(),
        }
    }

    /// The mount points, in the order of the table.
    pub fn mounts(&self) -> &[Mount] {
        &self.mounts
    }

    /// The source of a folder that the file system resolved, every link followed: `major:minor`,
    /// a space, and the folder of that file system, the root of the deepest mount point at or
    /// above the folder joined with the rest of the folder below that point. Of two mounts at one
    /// point, the later in the table stands, as it hides the earlier. `None` for a folder that is
    /// not absolute, and where no mount point is at or above it.
    ///
    /// A mount point is compared by its names, so a point is above a folder where its names begin
    /// the folder's, and `/srv` is not above `/srv2`. A mount that a later mount above its point
    /// hides is still read as the deepest: the table of a node rarely holds one.
    pub fn source(&self, resolved: &str) -> Option<String> {
        if !resolved.starts_with('/') {
            return None;
        }
        let folder = names(resolved);
        let (mount, below) = self
            .mounts
            .iter()
            .filter_map(|mount| {
                let point = names(&mount.point);
                let below = folder.strip_prefix(point.as_slice())?;
                Some((point.len(), mount, below))
            })
            // Of the deepest points, the last: the later of two mounts at one point.
            .max_by_key(|(depth, _, _)| *depth)
            .map(|(_, mount, below)| (mount, below))?;
        let root = &mount.root;
        let joined = match (below.is_empty(), root.ends_with('/')) {
            (true, _) => root.clone(),
            (false, true) => format!("{root}{}", below.join("/")),
            (false, false) => format!("{root}/{}", below.join("/")),
        };
        Some(format!("{} {joined}", mount.device))
    }
}

/// The names of an absolute folder, without the empty ones that separators in a row and at the
/// end leave.
fn names(folder: &str) -> Vec<&str> {
    folder.split('/').filter(|name| !name.is_empty()).collect()
}

/// The mount of a line of the table, where it reads.
fn mount(line: &str) -> Option<Mount> {
    let fields: Vec<&str> = line.split(' ').collect();
    let [id, parent, device, root, point, _options, rest @ ..] = fields.as_slice() else {
        return None;
    };
    fn number(text: &str) -> bool {
        !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
    }
    let (major, minor) = device.split_once(':')?;
    let separated = rest
        .iter()
        .position(|field| *field == "-")
        .is_some_and(|at| rest.len() >= at + 3);
    let (root, point) = (unescape(root), unescape(point));
    let reads = number(id)
        && number(parent)
        && number(major)
        && number(minor)
        && separated
        && root.starts_with('/')
        && point.starts_with('/');
    reads.then(|| Mount {
        device: (*device).to_owned(),
        root,
        point,
    })
}

/// A path of the table with its escapes read: `\040`, `\011`, `\012` and `\134` are a space, a
/// tab, a line feed and a backslash. Any other backslash stays as it is.
fn unescape(path: &str) -> String {
    const ESCAPES: [(&str, char); 4] = [("040", ' '), ("011", '\t'), ("012", '\n'), ("134", '\\')];
    let mut read = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(at) = rest.find('\\') {
        read.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        match ESCAPES.iter().find(|(digits, _)| after.starts_with(digits)) {
            Some((digits, character)) => {
                read.push(*character);
                rest = &after[digits.len()..];
            }
            None => {
                read.push('\\');
                rest = after;
            }
        }
    }
    read.push_str(rest);
    read
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the table is read.
    const TABLE: &str = "Mounts in crates/hive-core/src/place/mounts.rs";

    /// The table of a container on a node: its root from an overlay, the folder of the person's
    /// work bound at `/workspace` and again at `/srv/shop`, the whole file system of that folder at
    /// `/data`, a tmpfs at `/srv/shop/cache`, and a second mount at `/srv/shop/cache` that hides
    /// the first.
    const CONTAINER: &str = "\
1290 1200 0:118 / / rw,relatime master:332 - overlay overlay rw,lowerdir=/x
1291 1290 0:121 / /proc rw,nosuid,nodev,noexec,relatime - proc proc rw
1300 1290 259:3 /home/dev/work/shopfront /workspace rw,relatime - ext4 /dev/vda3 rw
1301 1290 259:3 /home/dev/work /srv rw,relatime shared:5 master:1 - ext4 /dev/vda3 rw
1302 1290 259:3 / /data rw,relatime - ext4 /dev/vda3 rw
1303 1301 0:130 / /srv/shopfront/cache rw - tmpfs tmpfs rw
1304 1303 0:131 / /srv/shopfront/cache rw - tmpfs tmpfs rw
";

    #[test]
    fn a_bind_mount_and_its_folder_have_one_source() {
        let mounts = Mounts::read(CONTAINER);
        assert_eq!(mounts.mounts().len(), 7);
        let one = Some("259:3 /home/dev/work/shopfront/src".to_owned());
        for spelling in [
            "/workspace/src",
            "/srv/shopfront/src",
            "/data/home/dev/work/shopfront/src",
            "/srv//shopfront/src/",
        ] {
            assert_eq!(
                mounts.source(spelling),
                one,
                "{spelling}: the root of the deepest point joined with the rest: {TABLE}"
            );
        }
        assert_eq!(
            mounts.source("/workspace").as_deref(),
            Some("259:3 /home/dev/work/shopfront"),
            "the point itself is its root"
        );
        assert_eq!(
            mounts.source("/srv").as_deref(),
            Some("259:3 /home/dev/work")
        );
        assert_eq!(
            mounts.source("/data").as_deref(),
            Some("259:3 /"),
            "the root of a whole file system"
        );
        assert_eq!(
            mounts.source("/srv/shopfront/cache/x").as_deref(),
            Some("0:131 /x"),
            "of two mounts at one point, the later stands: {TABLE}"
        );
        assert_eq!(
            mounts.source("/srv2/shop").as_deref(),
            Some("0:118 /srv2/shop"),
            "a point is above a folder by its names, not its letters"
        );
        assert_eq!(mounts.source("/").as_deref(), Some("0:118 /"));
        for relative in ["workspace/src", "", "./srv"] {
            assert_eq!(mounts.source(relative), None, "{relative}");
        }
        assert_eq!(
            Mounts::read("").source("/srv"),
            None,
            "no point is above a folder of an empty table"
        );
    }

    #[test]
    fn an_escaped_point_reads_as_its_characters() {
        let table = "\
40 1 8:1 /home/dev/a\\040b\\011c /mnt/my\\040disk rw - ext4 /dev/sda1 rw
41 1 8:2 /back\\134slash /mnt/line\\012feed rw - ext4 /dev/sda2 rw
42 1 8:3 / /mnt/kept\\134040\\041 rw - ext4 /dev/sda3 rw
";
        let mounts = Mounts::read(table);
        let read: Vec<(&str, &str)> = mounts
            .mounts()
            .iter()
            .map(|mount| (mount.root.as_str(), mount.point.as_str()))
            .collect();
        assert_eq!(
            read,
            [
                ("/home/dev/a b\tc", "/mnt/my disk"),
                ("/back\\slash", "/mnt/line\nfeed"),
                ("/", "/mnt/kept\\040\\041"),
            ],
            "each escape reads as its character, once, from the left: {TABLE}"
        );
        assert_eq!(
            mounts.source("/mnt/my disk/shop").as_deref(),
            Some("8:1 /home/dev/a b\tc/shop")
        );
    }

    #[test]
    fn a_line_that_does_not_read_is_left_out() {
        let good = "22 1 259:3 / / rw,relatime shared:1 - ext4 /dev/vda3 rw";
        let table = [
            "",
            "garbage",
            "22 1 259:3 / /srv",
            "22 1 259:3 / /srv rw",
            "22 1 259:3 / /srv rw shared:1",
            "22 1 259:3 / /srv rw - ext4",
            "x 1 259:3 / /srv rw - ext4 /dev/vda3 rw",
            "22 -1 259:3 / /srv rw - ext4 /dev/vda3 rw",
            "22 1 2593 / /srv rw - ext4 /dev/vda3 rw",
            "22 1 259: / /srv rw - ext4 /dev/vda3 rw",
            "22 1 :3 / /srv rw - ext4 /dev/vda3 rw",
            "22 1 259:3 srv /srv rw - ext4 /dev/vda3 rw",
            "22 1 259:3 / srv rw - ext4 /dev/vda3 rw",
            "22  1 259:3 / /srv rw - ext4 /dev/vda3 rw",
            good,
        ]
        .join("\n");
        let mounts = Mounts::read(&table);
        assert_eq!(
            mounts.mounts(),
            [Mount {
                device: "259:3".to_owned(),
                root: "/".to_owned(),
                point: "/".to_owned(),
            }],
            "only the line that reads is kept: {TABLE}"
        );
        assert_eq!(mounts.source("/srv").as_deref(), Some("259:3 /srv"));
    }
}
