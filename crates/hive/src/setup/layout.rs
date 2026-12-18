//! Where setup puts things: the folder of the binary and the home.
//!
//! | System | The folder of the binary |
//! |---|---|
//! | Windows | `%LOCALAPPDATA%\Programs\Hive\bin`, the folder of programs of one user |
//! | macOS | `~/.local/bin` |
//! | Linux | `$XDG_BIN_HOME` where it is a full path, else `~/.local/bin` |
//!
//! The home is the one of `crate::daemon::home::here`: `HIVE_HOME`, or `.hive` in the user's
//! folder. Under a prefix the binary lies in the prefix, and the home as well unless `--home`
//! names one; the home under a prefix is never the default one.
//!
//! A layout is a value made from the environment that is given to it, so a test makes any layout
//! of any system without touching the process's own environment.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use hive_core::place::System;

/// The name of the folder of the binary under a prefix.
pub const PREFIX_BIN: &str = "bin";

/// The name of the home under a prefix.
pub const PREFIX_HOME: &str = "home";

/// The name of the program's file on a system.
pub fn program_name(system: System) -> &'static str {
    match system {
        System::Windows => "hive.exe",
        System::MacOs | System::Linux => "hive",
    }
}

/// Where setup puts the binary and where the home is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Layout {
    /// The system that the layout is for.
    pub system: System,
    /// The folder of the binary, as a full path.
    pub bin: PathBuf,
    /// The home, as a full path.
    pub home: PathBuf,
    /// Whether the home is the default one, `.hive` in the user's folder.
    pub default_home: bool,
    /// The prefix that holds both, where setup runs under one.
    pub prefix: Option<PathBuf>,
}

/// Why no layout could be made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NoLayout {
    /// The environment names no folder of the user.
    NoUser,
    /// The prefix is no full path.
    PrefixNotFull(PathBuf),
    /// The home that `--home` names is no full path.
    HomeNotFull(PathBuf),
}

impl Layout {
    /// The layout of the user: `env` reads a variable of the environment, `user` is the user's
    /// folder and `home` is the home that the command runs in.
    pub fn of_user(
        system: System,
        env: &dyn Fn(&str) -> Option<OsString>,
        user: Option<&Path>,
        home: &Path,
    ) -> Result<Self, NoLayout> {
        let user = user.ok_or(NoLayout::NoUser)?;
        if !home.is_absolute() {
            return Err(NoLayout::HomeNotFull(home.to_owned()));
        }
        let bin = bin_folder(system, env, user);
        let default_home = home == user.join(".hive");
        Ok(Self {
            system,
            bin,
            home: home.to_owned(),
            default_home,
            prefix: None,
        })
    }

    /// The layout under `prefix`, a full path: `<prefix>/bin`, and the home `home` where it is
    /// given, else `<prefix>/home`.
    pub fn under(system: System, prefix: &Path, home: Option<&Path>) -> Result<Self, NoLayout> {
        if !prefix.is_absolute() {
            return Err(NoLayout::PrefixNotFull(prefix.to_owned()));
        }
        if let Some(home) = home.filter(|home| !home.is_absolute()) {
            return Err(NoLayout::HomeNotFull(home.to_owned()));
        }
        Ok(Self {
            system,
            bin: prefix.join(PREFIX_BIN),
            home: home.map_or_else(|| prefix.join(PREFIX_HOME), Path::to_owned),
            default_home: false,
            prefix: Some(prefix.to_owned()),
        })
    }

    /// The installed program: the file in the folder of the binary.
    pub fn program(&self) -> PathBuf {
        self.bin.join(program_name(self.system))
    }
}

/// The folder of the binary of the user on `system` (the module doc).
pub fn bin_folder(system: System, env: &dyn Fn(&str) -> Option<OsString>, user: &Path) -> PathBuf {
    let full = |name: &str| {
        env(name)
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute())
    };
    match system {
        System::Windows => full("LOCALAPPDATA")
            .unwrap_or_else(|| user.join("AppData").join("Local"))
            .join("Programs")
            .join("Hive")
            .join("bin"),
        System::MacOs => user.join(".local").join("bin"),
        System::Linux => full("XDG_BIN_HOME").unwrap_or_else(|| user.join(".local").join("bin")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A full path of this system for an invented folder: under `C:\` on Windows and `/` elsewhere.
    fn full(parts: &[&str]) -> PathBuf {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        parts
            .iter()
            .fold(PathBuf::from(root), |path, part| path.join(part))
    }

    /// An environment of the variables given, and of no other.
    fn env_of(pairs: Vec<(&'static str, OsString)>) -> impl Fn(&str) -> Option<OsString> {
        move |name| {
            pairs
                .iter()
                .find(|(named, _)| *named == name)
                .map(|(_, value)| value.clone())
        }
    }

    #[test]
    fn the_folder_of_the_binary_on_each_system() {
        let user = full(&["users", "someone"]);
        let local = full(&["users", "someone", "Local Data"]);
        let windows = env_of(vec![("LOCALAPPDATA", local.clone().into_os_string())]);
        assert_eq!(
            bin_folder(System::Windows, &windows, &user),
            local.join("Programs").join("Hive").join("bin"),
            "Windows: the folder of programs of the user, under LOCALAPPDATA"
        );
        assert_eq!(
            bin_folder(System::Windows, &env_of(Vec::new()), &user),
            user.join("AppData")
                .join("Local")
                .join("Programs")
                .join("Hive")
                .join("bin"),
            "Windows without LOCALAPPDATA: its place in the user's folder"
        );
        let xdg = env_of(vec![(
            "XDG_BIN_HOME",
            full(&["elsewhere", "bin"]).into_os_string(),
        )]);
        assert_eq!(
            bin_folder(System::MacOs, &xdg, &user),
            user.join(".local").join("bin"),
            "macOS: ~/.local/bin, whatever XDG_BIN_HOME says"
        );
        assert_eq!(
            bin_folder(System::Linux, &env_of(Vec::new()), &user),
            user.join(".local").join("bin")
        );
        assert_eq!(program_name(System::Windows), "hive.exe");
        assert_eq!(program_name(System::MacOs), "hive");
        assert_eq!(program_name(System::Linux), "hive");
        let home = user.join(".hive");
        let layout = Layout::of_user(System::Linux, &env_of(Vec::new()), Some(&user), &home)
            .expect("a user has a layout");
        assert_eq!(
            (layout.program(), layout.default_home, layout.prefix),
            (user.join(".local").join("bin").join("hive"), true, None)
        );
        let other = Layout::of_user(
            System::Linux,
            &env_of(Vec::new()),
            Some(&user),
            &user.join("work-home"),
        )
        .expect("a user has a layout");
        assert!(
            !other.default_home,
            "a home that HIVE_HOME names is no default"
        );
        assert_eq!(
            Layout::of_user(System::Linux, &env_of(Vec::new()), None, &home),
            Err(NoLayout::NoUser)
        );
    }

    #[test]
    fn xdg_bin_home_counts_only_as_a_full_path() {
        let user = full(&["users", "someone"]);
        let named = full(&["users", "someone", "programs"]);
        let xdg = |value: OsString| env_of(vec![("XDG_BIN_HOME", value)]);
        assert_eq!(
            bin_folder(System::Linux, &xdg(named.clone().into_os_string()), &user),
            named
        );
        for value in ["programs", "", "./bin"] {
            assert_eq!(
                bin_folder(System::Linux, &xdg(value.into()), &user),
                user.join(".local").join("bin"),
                "XDG_BIN_HOME {value:?} is no full path, so it counts for none"
            );
        }
    }

    #[test]
    fn a_prefix_holds_the_binary_and_the_home_unless_home_is_given() {
        let prefix = full(&["work", "prefix"]);
        let layout = Layout::under(System::Linux, &prefix, None).expect("a full path");
        assert_eq!(
            layout,
            Layout {
                system: System::Linux,
                bin: prefix.join("bin"),
                home: prefix.join("home"),
                default_home: false,
                prefix: Some(prefix.clone()),
            }
        );
        assert_eq!(layout.program(), prefix.join("bin").join("hive"));
        let home = full(&["work", "other-home"]);
        let layout = Layout::under(System::Windows, &prefix, Some(&home)).expect("a full path");
        assert_eq!(layout.home, home, "--home names the home under a prefix");
        assert_eq!(layout.program(), prefix.join("bin").join("hive.exe"));
        assert!(!layout.default_home);
    }

    #[test]
    fn a_relative_prefix_is_refused() {
        let prefix = Path::new("work").join("prefix");
        assert_eq!(
            Layout::under(System::Linux, &prefix, None),
            Err(NoLayout::PrefixNotFull(prefix))
        );
    }

    #[test]
    fn a_relative_home_is_refused() {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        let prefix = Path::new(root).join("work").join("prefix");
        let home = Path::new("work").join("home");
        assert_eq!(
            Layout::under(System::Linux, &prefix, Some(&home)),
            Err(NoLayout::HomeNotFull(home.clone()))
        );
        let user = Path::new(root).join("work").join("user");
        assert_eq!(
            Layout::of_user(System::Linux, &|_| None, Some(&user), &home),
            Err(NoLayout::HomeNotFull(home))
        );
    }
}
