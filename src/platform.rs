use std::env;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result};
use fs2::FileExt;

pub struct TimerResolution;

impl TimerResolution {
    fn new() -> Self {
        #[cfg(windows)]
        unsafe {
            windows::Win32::Media::timeBeginPeriod(1);
        }
        Self
    }
}

impl Drop for TimerResolution {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            windows::Win32::Media::timeEndPeriod(1);
        }
    }
}

pub fn timer_resolution() -> TimerResolution {
    TimerResolution::new()
}

/// NUL-terminated UTF-16 buffer for Win32 wide-string APIs.
#[cfg(all(windows, feature = "gui"))]
pub(crate) fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Directory named by an environment variable, ignoring empty values.
pub fn env_dir(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The current user's home directory.
///
/// Windows exposes `USERPROFILE`, Unix uses `HOME`. Exports, profiles and
/// autostart files all need the same lookup, so it lives here once.
pub fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    if let Some(home) = env_dir("USERPROFILE") {
        return Some(home);
    }

    env_dir("HOME")
}

#[cfg(unix)]
fn runtime_dir(name: &str) -> PathBuf {
    if let Some(dir) = env::var_os("XDG_RUNTIME_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir).join(name);
        }
    }

    env::temp_dir().join(format!("{name}-{}", unsafe { libc::getuid() }))
}

#[cfg(unix)]
fn instance_dir() -> PathBuf {
    runtime_dir("v-autoclicker")
}

#[cfg(windows)]
fn local_app_dir(name: &str) -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join(name)
}

#[cfg(windows)]
fn instance_dir() -> PathBuf {
    local_app_dir("V-AutoClicker")
}

pub fn ensure_instance_dir() -> io::Result<PathBuf> {
    let dir = instance_dir();

    if !dir.exists() {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir)?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        use std::os::unix::fs::PermissionsExt;

        let metadata = fs::symlink_metadata(&dir)?;
        if !metadata.file_type().is_dir() || metadata.uid() != unsafe { libc::getuid() } {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("unsafe runtime directory: {}", dir.display()),
            ));
        }
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    }

    Ok(dir)
}

#[cfg(unix)]
pub fn socket_path() -> io::Result<PathBuf> {
    Ok(ensure_instance_dir()?.join("daemon.sock"))
}

#[cfg(all(unix, feature = "gui"))]
pub(crate) fn gui_socket_name(dir: &Path) -> io::Result<PathBuf> {
    Ok(dir.join("gui.sock"))
}

#[cfg(windows)]
pub(crate) fn pipe_name_for(prefix: &str, dir: &Path) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;

    for byte in dir.as_os_str().to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }

    format!("{prefix}-{hash:016x}")
}

#[cfg(windows)]
pub fn pipe_name() -> String {
    pipe_name_for("v-autoclicker", &instance_dir())
}

/// Whether the current process runs with administrator privileges. UIPI keeps
/// a non-elevated process from sending input to elevated windows, so the GUI
/// warns the user instead of silently doing nothing.
#[cfg(windows)]
pub fn is_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }

        let mut elevation = TOKEN_ELEVATION::default();
        let mut returned = 0u32;
        let result = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        );
        let _ = CloseHandle(token);

        result.is_ok() && elevation.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    false
}

/// Relaunch the GUI through the UAC prompt so it can interact with elevated
/// applications.
#[cfg(windows)]
pub fn restart_elevated() -> Result<()> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::HSTRING;

    let executable = env::current_exe().context("cannot resolve the current executable path")?;
    let file = HSTRING::from(executable.as_os_str());
    let operation = HSTRING::from("runas");
    let result = unsafe {
        ShellExecuteW(
            None,
            &operation,
            &file,
            windows::core::PCWSTR::null(),
            windows::core::PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };

    if result.0 as isize <= 32 {
        anyhow::bail!(
            "failed to restart with administrator privileges (ShellExecute returned {})",
            result.0 as isize
        );
    }

    Ok(())
}

pub struct InstanceLock {
    _file: File,
}

impl InstanceLock {
    pub fn acquire() -> Result<Option<Self>> {
        let dir = ensure_instance_dir().context("failed to prepare the runtime directory")?;
        Self::acquire_in(&dir, "daemon.lock")
    }

    pub(crate) fn acquire_in(dir: &Path, name: &str) -> Result<Option<Self>> {
        let path = dir.join(name);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .with_context(|| format!("failed to open {}", path.display()))?;

        match file.try_lock_exclusive() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(error) if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
                Ok(None)
            }
            Err(error) => Err(error).with_context(|| format!("failed to lock {}", path.display())),
        }
    }
}

pub fn daemon_executable() -> Result<PathBuf> {
    let current = env::current_exe().context("cannot resolve the current executable path")?;
    Ok(current)
}

/// Configure a command to run detached from the current console and session.
///
/// Unix starts a new session so closing the terminal does not signal the
/// child; Windows disables the console window. Both the daemon and a relaunched
/// executable need exactly this setup.
pub fn detach(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;

        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                }
            });
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW);
    }
}

pub fn spawn_daemon(extra_args: &[String]) -> Result<()> {
    let executable = daemon_executable()?;
    let mut command = Command::new(executable);
    command
        .args(extra_args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    detach(&mut command);

    command
        .spawn()
        .context("failed to spawn the daemon process")?;

    Ok(())
}

/// Open a link in the user's default browser.
pub fn open_url(url: &str) -> Result<()> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::HSTRING;

        let operation = HSTRING::from("open");
        let file = HSTRING::from(url);
        let result = unsafe {
            ShellExecuteW(
                None,
                &operation,
                &file,
                windows::core::PCWSTR::null(),
                windows::core::PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if result.0 as isize <= 32 {
            anyhow::bail!(
                "failed to open the link (ShellExecute returned {})",
                result.0 as isize
            );
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        Command::new("xdg-open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("failed to open the link with xdg-open")?;
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn pipe_name_keeps_its_fnv_format() {
        // The name is part of the IPC contract: changing the hash would
        // silently stop the build from reaching a running daemon.
        assert_eq!(
            pipe_name_for(
                "v-autoclicker",
                std::path::Path::new(r"C:\Users\test\AppData\Local\V-AutoClicker"),
            ),
            "v-autoclicker-101266c0d98dadcd"
        );
    }
}
