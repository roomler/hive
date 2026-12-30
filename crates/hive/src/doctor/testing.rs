//! A machine of a unit test of the doctor, whose every fact the test sets, and which starts no
//! child.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_core::clock::{Clock, SimulatedClock};
use hive_core::place::System;
use hive_core::time::Timestamp;
use hive_store::sqlite::local::Roots;

use super::checks::Given;
use super::machine::{Installed, Machine, Ran, SystemProxy};
use crate::setup::record::{self, HarnessDone, LogonDone, PathDone, Record};

/// The record of a setup of `program` with `--no-path --no-logon --no-harness`.
pub(crate) fn record(program: &Path) -> Record {
    Record {
        setup: record::FORMAT,
        hive: "0.1.0".to_owned(),
        prefix: None,
        program: program.to_owned(),
        made: Vec::new(),
        made_home: true,
        path: PathDone::NotAsked,
        logon: Some(LogonDone::Started),
        harness: HarnessDone::NotAsked,
        harness_asked: Some(false),
        looked_at: Vec::new(),
        import_asked: None,
        listed: Vec::new(),
    }
}

/// A machine of a test.
pub(crate) struct Fake {
    pub(crate) system: System,
    pub(crate) vars: BTreeMap<String, OsString>,
    pub(crate) user: Option<PathBuf>,
    pub(crate) this: PathBuf,
    pub(crate) here: PathBuf,
    pub(crate) clock: SimulatedClock,
    pub(crate) roots: Roots,
    /// Each answer of the system that may not read is a result, whose error the test chooses.
    pub(crate) long_paths: Result<Option<u32>, io::ErrorKind>,
    pub(crate) proxy: Result<Option<SystemProxy>, io::ErrorKind>,
    pub(crate) logon: Result<Installed, io::ErrorKind>,
    pub(crate) lingering: Result<Option<bool>, io::ErrorKind>,
    pub(crate) managed: Vec<PathBuf>,
    pub(crate) policy: Result<Option<String>, io::ErrorKind>,
    /// What each child answers, by the name of its program's file: its code and its output.
    pub(crate) children: BTreeMap<String, (Option<i32>, String)>,
    /// How long each child takes, as its clock would count it.
    pub(crate) took: Duration,
}

impl Fake {
    /// A machine of this system whose folders lie in `folder`, which the test made.
    pub(crate) fn in_folder(folder: &Path) -> Self {
        Self {
            system: System::here(),
            vars: BTreeMap::new(),
            user: Some(folder.to_owned()),
            this: folder.join("hive"),
            here: folder.to_owned(),
            clock: SimulatedClock::new(Timestamp::MIN),
            roots: Roots::default(),
            long_paths: Ok(Some(1)),
            proxy: Ok(None),
            logon: Ok(Installed::No),
            lingering: Ok(Some(true)),
            managed: Vec::new(),
            policy: Ok(None),
            children: BTreeMap::new(),
            took: Duration::ZERO,
        }
    }

    /// Sets a variable.
    pub(crate) fn set(&mut self, name: &str, value: impl Into<OsString>) {
        self.vars.insert(name.to_owned(), value.into());
    }

    /// What the checks are given on this machine, for `home`.
    pub(crate) fn given(&self, home: &Path) -> Given<'_> {
        Given {
            machine: self,
            home: home.to_owned(),
            record: None,
            record_unread: None,
            profiles: Vec::new(),
            beside: Vec::new(),
            hive: "0.1.0",
            built_at: None,
        }
    }
}

impl Machine for Fake {
    fn system(&self) -> System {
        self.system
    }

    fn var(&self, name: &str) -> Option<OsString> {
        self.vars.get(name).cloned()
    }

    fn user(&self) -> Option<PathBuf> {
        self.user.clone()
    }

    fn this(&self) -> io::Result<PathBuf> {
        Ok(self.this.clone())
    }

    fn here(&self) -> io::Result<PathBuf> {
        Ok(self.here.clone())
    }

    fn run(
        &self,
        program: &Path,
        _: &[OsString],
        _: &[(OsString, OsString)],
        _: &[u8],
        _: Duration,
    ) -> io::Result<Ran> {
        let name = program
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (code, output) = self
            .children
            .get(&name)
            .cloned()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        Ok(Ran {
            code,
            output: output.into_bytes(),
            errors: Vec::new(),
            took: self.took,
        })
    }

    fn clock(&self) -> &dyn Clock {
        &self.clock
    }

    fn roots(&self) -> Roots {
        self.roots.clone()
    }

    fn long_paths(&self) -> io::Result<Option<u32>> {
        self.long_paths.map_err(io::Error::from)
    }

    fn system_proxy(&self) -> io::Result<Option<SystemProxy>> {
        self.proxy.clone().map_err(io::Error::from)
    }

    fn logon(&self, _: &Path, _: &Path) -> io::Result<Installed> {
        self.logon.clone().map_err(io::Error::from)
    }

    fn lingering(&self) -> io::Result<Option<bool>> {
        self.lingering.map_err(io::Error::from)
    }

    fn managed_settings(&self) -> Vec<PathBuf> {
        self.managed.clone()
    }

    fn policy(&self) -> io::Result<Option<String>> {
        self.policy.clone().map_err(io::Error::from)
    }
}
