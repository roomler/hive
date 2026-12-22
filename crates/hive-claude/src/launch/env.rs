//! The environment of a launched session: the daemon's own, less what would override what Hive
//! sets in one place, with the profile and the login of the placement's account.
//!
//! The variables are changed for the launched process only ([`EnvPlan::handed`]), and for the
//! program as it is asked for its version ([`EnvPlan::apply`]). Nothing here changes the environment
//! of the daemon, of the person's shell or of the machine.
//!
//! # What is removed, what is set and what is kept
//!
//! The account, the model and the effort that Hive chooses are the ones the session uses. So a
//! launch removes every variable of the vendor's reference that names a model, an effort or the
//! reasoning, a provider and its endpoint, a login, a key, a token or a header that can carry one
//! ([`OVERRIDES`], [`LOGINS`]), and a settings file that sets one in its `env` refuses the launch.
//! It sets the profile's folder ([`CONFIG_DIR`]), the key of an API account where the login is
//! one ([`API_KEY`]), and the folder of Anthropic profiles ([`ANTHROPIC_CONFIG`]) to one of the
//! session's own that holds no profile ([`make_anthropic_folder`]): an active federation profile
//! in the machine's default folder of Anthropic profiles ranks above the login of a profile even
//! with no variable set, and a folder with no `active_config` and no profile named `default` has
//! no active profile. A sign-in to a Console account without an API key is kept as such a profile,
//! outside the profile's folder and shared by every one, so it is no login of a profile and a
//! launch does not use it. It keeps what chooses no account, model or effort: the proxies
//! (`HTTP_PROXY`, `HTTPS_PROXY`, `NO_PROXY`), which are the machine's network; the client
//! certificate and key of a gateway (`CLAUDE_CODE_CLIENT_CERT`, `CLAUDE_CODE_CLIENT_KEY`,
//! `CLAUDE_CODE_CLIENT_KEY_PASSPHRASE`); `MCP_CLIENT_SECRET`, `CLAUDE_CODE_MESSAGING_TOKEN` and
//! `CLAUDE_CODE_OAUTH_SCOPES`; and the endpoints and headers of telemetry
//! (`OTEL_EXPORTER_OTLP_ENDPOINT`, `OTEL_EXPORTER_OTLP_HEADERS`, `BETA_TRACING_ENDPOINT`).
//! It states two things to the hooks of the session: the tested version of the harness
//! ([`LAUNCHED_VERSION`]), and the session that Hive launched, with its folder and the points at
//! which the launch gave it a hook ([`LAUNCHED_SESSION`]). A settings file that sets either refuses
//! the launch as well.
//! `apiKeyHelper` is a setting and no variable, so this module leaves it to the control of a
//! launch, which is to refuse a workspace whose settings set it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fmt, fs, io};

use hive_adapter::HarnessVersion;
use hive_core::id::ExternalId;

use super::rules;
use crate::setup::launched::Launched;
use crate::setup::{LAUNCHED_SESSION, LAUNCHED_VERSION};

/// The variable that names the configuration folder of the harness: the profile.
pub const CONFIG_DIR: &str = "CLAUDE_CONFIG_DIR";

/// The variable through which a key of an API account reaches the harness, and no other way.
pub const API_KEY: &str = "ANTHROPIC_API_KEY";

/// The variable that names the folder of Anthropic profiles, the files of an `ant` sign-in and of
/// a federation of the identity of a workload.
pub const ANTHROPIC_CONFIG: &str = "ANTHROPIC_CONFIG_DIR";

/// The name of the folder of Anthropic profiles in the session's own folder.
pub const ANTHROPIC_FOLDER: &str = "anthropic";

/// Variables that would override the model or the effort that a launch sets in one place, for the
/// session or for every worker in it, each with what it would override. A launch removes each
/// from the environment of its process.
pub const OVERRIDES: &[(&str, &str)] = &[
    (
        "CLAUDE_CODE_EFFORT_LEVEL",
        "overrides the effort of the session and of every worker definition",
    ),
    ("ANTHROPIC_MODEL", "overrides the model of the session"),
    (
        "CLAUDE_CODE_SUBAGENT_MODEL",
        "overrides the model of every worker",
    ),
    (
        "ANTHROPIC_DEFAULT_OPUS_MODEL",
        "moves a name of a model to another model",
    ),
    (
        "ANTHROPIC_DEFAULT_SONNET_MODEL",
        "moves a name of a model to another model",
    ),
    (
        "ANTHROPIC_DEFAULT_HAIKU_MODEL",
        "moves a name of a model to another model",
    ),
    (
        "ANTHROPIC_DEFAULT_FABLE_MODEL",
        "moves a name of a model to another model",
    ),
    (
        "ANTHROPIC_DEFAULT_MODEL",
        "sets the model that a session starts on",
    ),
    (
        "CLAUDE_CODE_SUBAGENT_EFFORT",
        "sets the effort of every worker",
    ),
    (
        "CLAUDE_CODE_SUBAGENT_MODEL_FORCE",
        "forces one model onto every worker",
    ),
    (
        "ANTHROPIC_SMALL_FAST_MODEL",
        "moves the small model to another model",
    ),
    (
        "MAX_THINKING_TOKENS",
        "overrides the reasoning budget that the effort sets",
    ),
    (
        "CLAUDE_CODE_WEB_SEARCH_MODEL",
        "sets the model of every web search",
    ),
    (
        "CLAUDE_CODE_AUTO_MODE_MODEL",
        "sets the model that judges the calls in the auto mode",
    ),
    (
        "CLAUDE_CODE_EXTRA_BODY",
        "merges its fields into every request, the effort and the reasoning among them",
    ),
    (
        "CLAUDE_CODE_DISABLE_THINKING",
        "leaves the reasoning out of every request",
    ),
    (
        "CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING",
        "turns the reasoning that the effort sets into a fixed budget",
    ),
];

/// Variables that would put the session on another account than the placement's, each with what
/// it names. A launch removes each, and then sets the one that its login needs.
pub const LOGINS: &[(&str, &str)] = &[
    (API_KEY, "a key of an API account"),
    ("ANTHROPIC_AUTH_TOKEN", "a bearer token of a gateway"),
    (
        "CLAUDE_CODE_OAUTH_TOKEN",
        "a long-lived token of a subscription",
    ),
    ("ANTHROPIC_BASE_URL", "another endpoint of the provider"),
    ("CLAUDE_CODE_USE_BEDROCK", "another provider"),
    ("CLAUDE_CODE_USE_VERTEX", "another provider"),
    ("CLAUDE_CODE_USE_FOUNDRY", "another provider"),
    ("CLAUDE_CODE_USE_ANTHROPIC_AWS", "another provider"),
    ("CLAUDE_CODE_USE_ANTHROPIC_GOOGLE_CLOUD", "another provider"),
    ("CLAUDE_CODE_USE_MANTLE", "another provider"),
    (
        "ANTHROPIC_PROFILE",
        "another profile of an account to sign in with",
    ),
    (
        "ANTHROPIC_FEDERATION_RULE_ID",
        "a sign-in by the identity of a workload",
    ),
    (
        "ANTHROPIC_ORGANIZATION_ID",
        "a sign-in by the identity of a workload",
    ),
    (
        "ANTHROPIC_AWS_API_KEY",
        "a key of an account of another provider",
    ),
    (
        "ANTHROPIC_FOUNDRY_API_KEY",
        "a key of an account of another provider",
    ),
    (
        "ANTHROPIC_FOUNDRY_AUTH_TOKEN",
        "a bearer token of another provider",
    ),
    (
        "AWS_BEARER_TOKEN_BEDROCK",
        "a key of an account of another provider",
    ),
    (
        "CLAUDE_CODE_OAUTH_REFRESH_TOKEN",
        "a refresh token of a subscription",
    ),
    (
        "ANTHROPIC_CUSTOM_HEADERS",
        "headers of every request, which can carry a credential",
    ),
    (
        ANTHROPIC_CONFIG,
        "the folder of Anthropic profiles, whose active profile can rank above the login",
    ),
    (
        "ANTHROPIC_IDENTITY_TOKEN",
        "a token of the identity of a workload",
    ),
    (
        "ANTHROPIC_IDENTITY_TOKEN_FILE",
        "the file of a token of the identity of a workload",
    ),
    (
        "ANTHROPIC_WORKSPACE_ID",
        "the workspace that a federated sign-in is billed to",
    ),
    (
        "ANTHROPIC_SERVICE_ACCOUNT_ID",
        "the account that a federated sign-in acts as",
    ),
    ("ANTHROPIC_AWS_BASE_URL", "another endpoint of a provider"),
    (
        "ANTHROPIC_AWS_WORKSPACE_ID",
        "the workspace of an account of another provider",
    ),
    (
        "ANTHROPIC_BEDROCK_BASE_URL",
        "another endpoint of a provider",
    ),
    (
        "ANTHROPIC_BEDROCK_MANTLE_BASE_URL",
        "another endpoint of a provider",
    ),
    (
        "ANTHROPIC_FOUNDRY_BASE_URL",
        "another endpoint of a provider",
    ),
    (
        "ANTHROPIC_FOUNDRY_RESOURCE",
        "the resource of an account of another provider",
    ),
    (
        "ANTHROPIC_GOOGLE_CLOUD_BASE_URL",
        "another endpoint of a provider",
    ),
    (
        "ANTHROPIC_GOOGLE_CLOUD_LOCATION",
        "the place of an account of another provider",
    ),
    (
        "ANTHROPIC_GOOGLE_CLOUD_PROJECT",
        "the project of an account of another provider",
    ),
    (
        "ANTHROPIC_GOOGLE_CLOUD_WORKSPACE_ID",
        "the workspace of an account of another provider",
    ),
    (
        "ANTHROPIC_VERTEX_BASE_URL",
        "another endpoint of a provider",
    ),
    (
        "ANTHROPIC_VERTEX_PROJECT_ID",
        "the project of an account of another provider",
    ),
];

/// The name of the variable of [`OVERRIDES`] or [`LOGINS`], or of one that the launch states to the
/// hooks ([`LAUNCHED_VERSION`], [`LAUNCHED_SESSION`]), that this name is, in any case, as the
/// environment of Windows reads a name in any case. `None` for every other name.
pub fn overriding(name: &str) -> Option<&'static str> {
    OVERRIDES
        .iter()
        .chain(LOGINS)
        .map(|(known, _)| *known)
        .chain([LAUNCHED_VERSION, LAUNCHED_SESSION])
        .find(|known| known.eq_ignore_ascii_case(name))
}

/// A value that may be a secret, as the key of an API account is. It has no `Display` and no
/// `Serialize`, and its `Debug` shows no part of it, so it reaches no log, no event and no reach.
/// Each copy is overwritten as it is let go.
#[derive(Clone, PartialEq, Eq)]
pub struct KeyValue(String);

impl KeyValue {
    /// The key, as the vault handed it.
    pub fn new(value: String) -> Self {
        Self(value)
    }

    /// The value itself, no copy of it, for what starts the process that gets it. That
    /// overwrites it in its turn.
    pub fn into_value(mut self) -> String {
        std::mem::take(&mut self.0)
    }

    /// Takes the value out, and gives the place that held it, overwritten.
    fn wiped(&mut self) -> Vec<u8> {
        let mut place = std::mem::take(&mut self.0).into_bytes();
        place.fill(0);
        std::hint::black_box(&place);
        place
    }
}

impl Drop for KeyValue {
    fn drop(&mut self) {
        self.wiped();
    }
}

impl From<String> for KeyValue {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl From<&str> for KeyValue {
    fn from(value: &str) -> Self {
        Self::new(value.to_owned())
    }
}

impl fmt::Debug for KeyValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeyValue(..)")
    }
}

/// How a launched session signs in to its account.
#[derive(Clone, Debug)]
pub enum Login {
    /// The person's own login, as the profile holds it. Hive reads no credential of it.
    Profile,
    /// An API account, with the key that the vault handed for this launch.
    Key(KeyValue),
}

/// A value that the environment of the process gets.
#[derive(Clone, Debug)]
pub enum EnvValue {
    /// A path.
    Path(PathBuf),
    /// A key, which [`KeyValue`] keeps out of every log.
    Key(KeyValue),
    /// A text that is no secret.
    Text(String),
}

/// What a launch changes in the environment of its process.
#[derive(Clone, Debug, Default)]
pub struct EnvPlan {
    /// The variables removed.
    pub remove: Vec<&'static str>,
    /// The variables set, after the removal.
    pub set: Vec<(&'static str, EnvValue)>,
}

/// What [`EnvPlan::handed`] gives: the names of the variables removed, and each variable set
/// with its value as the process gets it, which is overwritten as it is let go.
pub type Handed = (Vec<String>, Vec<(String, KeyValue)>);

impl EnvPlan {
    /// States to the hooks of the session the tested version of the harness that runs it, and what
    /// the launch gave it: the harness's id of the session, its own `folder`, in which its keeper
    /// records the harness that it starts, and the points at which it has a hook of the launch.
    ///
    /// # Errors
    ///
    /// Where the folder is a path that is no text, which no variable of the hooks can name.
    pub fn launched(
        &mut self,
        session: &ExternalId,
        folder: &Path,
        version: &HarnessVersion,
    ) -> io::Result<()> {
        let folder = folder.to_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the folder of the session is a path that is no text, so no hook can be told of it",
            )
        })?;
        let said = Launched::new(&session.reported(), folder, rules::points());
        self.set.extend([
            (
                LAUNCHED_VERSION,
                EnvValue::Text(version.as_str().to_owned()),
            ),
            (LAUNCHED_SESSION, EnvValue::Text(said.text())),
        ]);
        Ok(())
    }

    /// The variables removed, and the variables set with each value as the process gets it, for
    /// the keeper of the daemon, which starts the process in its turn and takes them on its
    /// standard input. It is the one place that hands a key on. A path that is no text, which the
    /// keeper could not take as the process gets it, is an error, before any key is copied.
    pub fn handed(&self) -> io::Result<Handed> {
        if let Some((name, _)) = self
            .set
            .iter()
            .find(|(_, value)| matches!(value, EnvValue::Path(path) if path.to_str().is_none()))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("the value of {name} is a path that is no text"),
            ));
        }
        let remove = self.remove.iter().map(|name| (*name).to_owned()).collect();
        let set = self
            .set
            .iter()
            .map(|(name, value)| {
                let value = match value {
                    EnvValue::Path(path) => path.to_str().unwrap_or_default().into(),
                    EnvValue::Key(key) => key.clone(),
                    EnvValue::Text(text) => text.as_str().into(),
                };
                ((*name).to_owned(), value)
            })
            .collect();
        Ok((remove, set))
    }

    /// Changes the environment of the program that is about to be asked for its version, and of no
    /// other process: the variables removed, then the paths set. A key it gives to none: a version
    /// needs no login, and a command keeps copies of its variables that nothing overwrites.
    pub fn apply(&self, command: &mut Command) {
        for name in &self.remove {
            command.env_remove(name);
        }
        for (name, value) in &self.set {
            match value {
                EnvValue::Path(path) => {
                    command.env(name, path);
                }
                EnvValue::Text(text) => {
                    command.env(name, text);
                }
                EnvValue::Key(_) => {}
            }
        }
    }
}

/// The environment of a launch on this profile with this login: every override and every login
/// removed, the profile named, the folder of Anthropic profiles named as `anthropic`, the
/// session's own ([`anthropic_folder`]), and the key set where the login is an API account's.
pub fn plan(profile: &Path, anthropic: &Path, login: &Login) -> EnvPlan {
    let remove = OVERRIDES
        .iter()
        .chain(LOGINS)
        .map(|(name, _)| *name)
        .collect();
    let mut set = vec![
        (CONFIG_DIR, EnvValue::Path(profile.to_path_buf())),
        (ANTHROPIC_CONFIG, EnvValue::Path(anthropic.to_path_buf())),
    ];
    if let Login::Key(key) = login {
        set.push((API_KEY, EnvValue::Key(key.clone())));
    }
    EnvPlan { remove, set }
}

/// The folder of Anthropic profiles of a session, in the session's own folder under the home.
pub fn anthropic_folder(session: &Path) -> PathBuf {
    session.join(ANTHROPIC_FOLDER)
}

/// Makes the folder of Anthropic profiles of a session, with the folders above it that are
/// missing, for its user alone, and refuses it where it holds anything, so that the session finds
/// no active profile in it. On the systems that have file modes it has the mode `0700`. On
/// Windows it has a protected DACL that gives its user and SYSTEM every right and names no other
/// principal, in the place of the rights that its folder hands down. A folder that is there is
/// given the same rights again before it is read.
pub fn make_anthropic_folder(folder: &Path) -> io::Result<()> {
    make_own_folder(folder)?;
    if let Some(entry) = fs::read_dir(folder)?.next() {
        return Err(io::Error::other(format!(
            "the folder of Anthropic profiles {} holds {}",
            folder.display(),
            entry?.file_name().to_string_lossy()
        )));
    }
    Ok(())
}

/// Makes a folder of a session, with the folders above it that are missing, for its user alone:
/// on the systems that have file modes with the mode `0700`, and on Windows with a protected DACL
/// that gives its user and SYSTEM every right, hands them down to what it holds, and names no
/// other principal. A folder that is there is given the same rights again.
pub fn make_own_folder(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
        builder.mode(0o700);
        builder.create(folder)?;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    builder.create(folder)?;
    #[cfg(windows)]
    rights::own(folder)?;
    Ok(())
}

/// Whether the folder is for its user alone: on the systems that have file modes, no right of its
/// group or of others; on Windows, a protected DACL whose every entry gives a right to its user or
/// to SYSTEM and to no other principal.
pub fn only_its_user(folder: &Path) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        Ok(fs::metadata(folder)?.permissions().mode() & 0o077 == 0)
    }
    #[cfg(windows)]
    {
        rights::only_its_user(folder)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = folder;
        Ok(true)
    }
}

/// The rights of the folder of Anthropic profiles on Windows: a protected DACL that gives its user
/// and SYSTEM every right, hands both down to what is made in it, and names no other principal, as
/// the home of Hive has. The standard library makes a folder with the rights that its folder hands
/// down and sets no rights, so this is done through the calls of Windows.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that set and read the DACL of the folder of Anthropic profiles, which the standard library does not give"
)]
mod rights {
    use std::ffi::c_void;
    use std::io;
    use std::iter;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        GetNamedSecurityInfoW, SE_FILE_OBJECT, SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_REVISION, ACL_SIZE_INFORMATION,
        AclSizeInformation, AddAccessAllowedAceEx, CONTAINER_INHERIT_ACE, CreateWellKnownSid,
        DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetAclInformation, GetLengthSid,
        GetSecurityDescriptorControl, GetTokenInformation, InitializeAcl, OBJECT_INHERIT_ACE,
        PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SE_DACL_PROTECTED,
        SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER, TokenUser, WinLocalSystemSid,
    };
    use windows_sys::Win32::Storage::FileSystem::FILE_ALL_ACCESS;
    use windows_sys::Win32::System::SystemServices::ACCESS_ALLOWED_ACE_TYPE;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// A SID in a buffer of its own, aligned as the calls that read it need.
    struct Sid(Vec<u32>);

    impl Sid {
        fn as_psid(&self) -> PSID {
            self.0.as_ptr().cast_mut().cast()
        }

        fn length(&self) -> usize {
            // SAFETY: the buffer holds a whole SID, which `user` or `system` wrote.
            unsafe { GetLengthSid(self.as_psid()) as usize }
        }
    }

    /// The SID of the user of this process.
    fn user() -> io::Result<Sid> {
        let mut token: HANDLE = ptr::null_mut();
        // SAFETY: the handle of the current process needs no closing, and the call writes the
        // handle of its token into `token`, which the `OwnedHandle` below closes.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `token` is a handle that the call above opened and that nothing else owns.
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut length = 0_u32;
        // SAFETY: a call with no buffer writes only the length that the information needs.
        unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                ptr::null_mut(),
                0,
                &raw mut length,
            )
        };
        // Words of eight bytes, so that the pointer in `TOKEN_USER` is aligned.
        let mut buffer = vec![0_u64; (length as usize).div_ceil(8)];
        // SAFETY: the buffer holds `length` bytes or more.
        let read = unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                buffer.as_mut_ptr().cast(),
                length,
                &raw mut length,
            )
        };
        if read == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call wrote a `TOKEN_USER` at the start of the buffer, whose SID lies in the
        // buffer, and the copy is made before the buffer is dropped.
        unsafe {
            let sid = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let size = GetLengthSid(sid) as usize;
            let mut copy = vec![0_u32; size.div_ceil(4)];
            ptr::copy_nonoverlapping(sid.cast::<u8>(), copy.as_mut_ptr().cast::<u8>(), size);
            Ok(Sid(copy))
        }
    }

    /// The SID of SYSTEM, the account of the system's own services.
    fn system() -> io::Result<Sid> {
        let mut size = SECURITY_MAX_SID_SIZE;
        let mut sid = vec![0_u32; (size as usize).div_ceil(4)];
        // SAFETY: the buffer holds `size` bytes, the most that any SID takes.
        let made = unsafe {
            CreateWellKnownSid(
                WinLocalSystemSid,
                ptr::null_mut(),
                sid.as_mut_ptr().cast(),
                &raw mut size,
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Sid(sid))
    }

    /// The path as the calls of Windows take it, ended by a null.
    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(iter::once(0))
            .collect()
    }

    /// Gives the folder a protected DACL that gives its user and SYSTEM every right, hands both
    /// down to what is made in it, and names no other principal, in the place of whatever DACL it
    /// had, the rights that its folder hands down among them.
    pub(super) fn own(folder: &Path) -> io::Result<()> {
        let user = user()?;
        let system = system()?;
        // An ACE is its header and its mask, and then its SID in the place of its last field.
        let ace = |sid: &Sid| size_of::<ACCESS_ALLOWED_ACE>() - size_of::<u32>() + sid.length();
        let mut words = vec![0_u32; (size_of::<ACL>() + ace(&user) + ace(&system)).div_ceil(4)];
        let size = u32::try_from(words.len() * 4).map_err(io::Error::other)?;
        let acl = words.as_mut_ptr().cast::<ACL>();
        let flags = OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE;
        // SAFETY: the ACL is the buffer `words` of `size` bytes, aligned to four, enough for its
        // two ACEs, and the SIDs are whole.
        let made = unsafe {
            InitializeAcl(acl, size, ACL_REVISION) != 0
                && AddAccessAllowedAceEx(acl, ACL_REVISION, flags, FILE_ALL_ACCESS, user.as_psid())
                    != 0
                && AddAccessAllowedAceEx(
                    acl,
                    ACL_REVISION,
                    flags,
                    FILE_ALL_ACCESS,
                    system.as_psid(),
                ) != 0
        };
        if !made {
            return Err(io::Error::last_os_error());
        }
        let path = wide(folder);
        // SAFETY: the path ends in a null, and the ACL lives in `words` through the call.
        let set = unsafe {
            SetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                acl,
                ptr::null(),
            )
        };
        if set != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(set.cast_signed()));
        }
        Ok(())
    }

    /// Whether the DACL of the folder is protected, and its every entry gives a right to its user
    /// or to SYSTEM and to no other principal.
    pub(super) fn only_its_user(folder: &Path) -> io::Result<bool> {
        let own = [user()?, system()?];
        let path = wide(folder);
        let mut dacl: *mut ACL = ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: the path ends in a null; the call writes a pointer into the descriptor, which it
        // allocates and which is freed below, and the DACL lies in it.
        let read = unsafe {
            GetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                &raw mut dacl,
                ptr::null_mut(),
                &raw mut descriptor,
            )
        };
        if read != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(read.cast_signed()));
        }
        // SAFETY: the descriptor is the one that the call allocated, the DACL lies in it, and it
        // is freed once, after the last read of either.
        let judged = unsafe { judged(descriptor, dacl, &own) };
        // SAFETY: the descriptor was allocated by the call above and is not read after this.
        unsafe { LocalFree(descriptor) };
        judged
    }

    /// The judgement of a descriptor and its DACL, which the caller keeps alive.
    unsafe fn judged(
        descriptor: PSECURITY_DESCRIPTOR,
        dacl: *mut ACL,
        own: &[Sid],
    ) -> io::Result<bool> {
        let mut control = 0_u16;
        let mut revision = 0_u32;
        // SAFETY: the descriptor is whole, as the caller holds.
        if unsafe { GetSecurityDescriptorControl(descriptor, &raw mut control, &raw mut revision) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        if control & SE_DACL_PROTECTED == 0 || dacl.is_null() {
            return Ok(false);
        }
        let mut size = ACL_SIZE_INFORMATION::default();
        // SAFETY: the DACL is whole, and the buffer is an `ACL_SIZE_INFORMATION`.
        let sized = unsafe {
            GetAclInformation(
                dacl,
                (&raw mut size).cast::<c_void>(),
                u32::try_from(size_of::<ACL_SIZE_INFORMATION>()).map_err(io::Error::other)?,
                AclSizeInformation,
            )
        };
        if sized == 0 {
            return Err(io::Error::last_os_error());
        }
        for index in 0..size.AceCount {
            let mut ace: *mut c_void = ptr::null_mut();
            // SAFETY: the index is below the count of the DACL's entries.
            if unsafe { GetAce(dacl, index, &raw mut ace) } == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: every entry begins with its header, and an entry that allows holds its SID
            // in the place of its last field.
            let theirs = unsafe {
                let header = &*ace.cast::<ACE_HEADER>();
                if u32::from(header.AceType) != ACCESS_ALLOWED_ACE_TYPE {
                    return Ok(false);
                }
                let sid: PSID = (&raw mut (*ace.cast::<ACCESS_ALLOWED_ACE>()).SidStart).cast();
                own.iter().any(|known| EqualSid(sid, known.as_psid()) != 0)
            };
            if !theirs {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    /// What a command's environment says of a name: removed (`Some(None)`), set, or untouched.
    fn of<'a>(command: &'a Command, name: &str) -> Option<Option<&'a OsStr>> {
        command
            .get_envs()
            .find(|(key, _)| *key == OsStr::new(name))
            .map(|(_, value)| value)
    }

    #[test]
    fn every_override_and_every_login_is_removed_and_the_profile_named() {
        let mut command = Command::new("harness");
        plan(
            Path::new("profile-folder"),
            Path::new("anthropic-folder"),
            &Login::Profile,
        )
        .apply(&mut command);
        for (name, _) in OVERRIDES.iter().chain(LOGINS) {
            if *name != ANTHROPIC_CONFIG {
                assert_eq!(of(&command, name), Some(None), "{name} is removed");
            }
        }
        assert_eq!(
            of(&command, CONFIG_DIR),
            Some(Some(OsStr::new("profile-folder")))
        );
        assert_eq!(
            of(&command, ANTHROPIC_CONFIG),
            Some(Some(OsStr::new("anthropic-folder")))
        );
        assert_eq!(
            command
                .get_envs()
                .filter(|(_, value)| value.is_some())
                .count(),
            2,
            "the profile and the folder of Anthropic profiles are the variables set on the \
             person's own login"
        );
    }

    #[test]
    fn a_key_is_handed_as_its_one_variable_and_reaches_no_command_and_no_debug() {
        let secret = "sk-planted-7f3e";
        let plan = plan(
            Path::new("profile-folder"),
            Path::new("anthropic-folder"),
            &Login::Key(KeyValue::new(secret.into())),
        );
        let mut command = Command::new("harness");
        plan.apply(&mut command);
        let (_, set) = plan.handed().expect("every path is text");
        let keys: Vec<&str> = set
            .iter()
            .filter(|(_, value)| value.0 == secret)
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(keys, [API_KEY]);
        // The command by which the program is asked for its version gets no key, its own or
        // another.
        for (name, _) in OVERRIDES.iter().chain(LOGINS) {
            if *name != ANTHROPIC_CONFIG {
                assert_eq!(of(&command, name), Some(None), "{name} is removed");
            }
        }
        assert!(!format!("{plan:?}").contains(secret), "{plan:?}");
        assert!(
            command
                .get_args()
                .all(|word| !word.to_string_lossy().contains(secret)),
            "the key is no word of the command"
        );
    }

    /// The place of a value is overwritten as the value is let go, in full and with nothing beside.
    #[test]
    fn a_value_is_overwritten_as_it_is_let_go() {
        let mut key = KeyValue::new("sk-planted-7f3e".into());
        assert_eq!(key.wiped(), [0; 15]);
        assert_eq!(key.into_value(), "");
    }

    #[test]
    fn a_name_overrides_in_any_case_and_no_other_name_does() {
        assert_eq!(overriding("anthropic_model"), Some("ANTHROPIC_MODEL"));
        assert_eq!(
            overriding("Claude_Code_Effort_Level"),
            Some("CLAUDE_CODE_EFFORT_LEVEL")
        );
        assert_eq!(overriding(API_KEY), Some(API_KEY));
        for name in [
            CONFIG_DIR,
            "PATH",
            "HOME",
            "ANTHROPIC_MODELS",
            "",
            "MAX_THINKING",
        ] {
            assert_eq!(overriding(name), None, "{name}");
        }
    }

    #[test]
    fn what_is_handed_is_what_the_process_gets() {
        let plan = EnvPlan {
            remove: vec!["CLAUDE_CODE_EFFORT_LEVEL"],
            set: vec![
                (
                    "CLAUDE_CONFIG_DIR",
                    EnvValue::Path(PathBuf::from("profiles/orchard")),
                ),
                (
                    "ANTHROPIC_API_KEY",
                    EnvValue::Key(KeyValue::new("invented-key-0000".into())),
                ),
            ],
        };
        let (remove, set) = plan.handed().expect("every path is text");
        assert_eq!(remove, ["CLAUDE_CODE_EFFORT_LEVEL"]);
        assert_eq!(
            set,
            [
                (
                    "CLAUDE_CONFIG_DIR".to_owned(),
                    PathBuf::from("profiles/orchard")
                        .display()
                        .to_string()
                        .into()
                ),
                ("ANTHROPIC_API_KEY".to_owned(), "invented-key-0000".into()),
            ]
        );
    }

    #[test]
    fn a_path_that_is_no_text_is_not_handed() {
        #[cfg(unix)]
        let path = {
            use std::os::unix::ffi::OsStrExt as _;
            PathBuf::from(std::ffi::OsStr::from_bytes(b"profiles/orch\xffard"))
        };
        #[cfg(windows)]
        let path = {
            use std::os::windows::ffi::OsStringExt as _;
            PathBuf::from(std::ffi::OsString::from_wide(&[0x6f, 0xd800, 0x72]))
        };
        let plan = EnvPlan {
            remove: Vec::new(),
            set: vec![
                ("CLAUDE_CONFIG_DIR", EnvValue::Path(path)),
                (
                    "ANTHROPIC_API_KEY",
                    EnvValue::Key(KeyValue::new("invented-key-0000".into())),
                ),
            ],
        };
        let error = plan
            .handed()
            .expect_err("a path that is no text was handed as another path");
        assert!(error.to_string().contains("CLAUDE_CONFIG_DIR"), "{error}");
    }
}
