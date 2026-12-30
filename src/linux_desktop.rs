//! Linux desktop integration shared by autostart and the Wayland portal.
//!
//! `xdg-desktop-portal` identifies unsandboxed applications by a desktop file
//! in the XDG data directories. Keep the application ID and the generated
//! launcher entry in one place so the portal registration always matches.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Reverse-DNS application ID matching the installed desktop file.
pub(crate) const APP_ID: &str = "io.github.savvhurt.VAutoClicker";
pub(crate) const ICON_NAME: &str = "v-autoclicker";

const NAME: &str = "V-AutoClicker";
const ICON: &[u8] = include_bytes!("../assets/icon/v-autoclicker-256.png");

/// Ensures a desktop entry for this executable is available to the portal.
///
/// Packaged installs already provide the entry in a system data directory, so
/// nothing is written there. Portable and development builds install a user
/// entry in `XDG_DATA_HOME`; this is what lets `Registry.Register` find the
/// application by ID.
pub(crate) fn ensure_menu_entry_for_current_exe() -> Result<()> {
    let system_entry_present = find_menu_entry(&data_dirs()).is_some();
    if system_entry_present {
        return Ok(());
    }

    let user_entry = data_home()?.join("applications").join(desktop_file_name());
    if user_entry.is_file() && !is_managed_entry(&user_entry) {
        return Ok(());
    }

    let executable = env::current_exe().context("cannot resolve the current executable path")?;
    install_menu_entry(&executable)?;
    install_icon()
}

fn is_managed_entry(path: &Path) -> bool {
    fs::read_to_string(path)
        .map(|entry| entry.contains("X-V-AutoClicker-Managed=true"))
        .unwrap_or(false)
}

pub(crate) fn install_menu_entry(executable: &Path) -> Result<()> {
    let path = data_home()?.join("applications").join(desktop_file_name());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }

    let entry = desktop_entry(executable, false, false);
    write_atomic(&path, entry.as_bytes())
}

pub(crate) fn install_icon() -> Result<()> {
    let path = data_home()?
        .join("icons/hicolor/256x256/apps")
        .join(format!("{ICON_NAME}.png"));
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    write_atomic(&path, ICON)
}

fn find_menu_entry(dirs: &[PathBuf]) -> Option<PathBuf> {
    let name = desktop_file_name();
    dirs.iter()
        .map(|directory| directory.join("applications").join(&name))
        .find(|path| path.is_file())
}

fn desktop_file_name() -> String {
    format!("{APP_ID}.desktop")
}

fn data_home() -> Result<PathBuf> {
    if let Some(directory) = crate::platform::env_dir("XDG_DATA_HOME") {
        return Ok(directory);
    }
    crate::platform::home_dir()
        .map(|home| home.join(".local/share"))
        .ok_or_else(|| anyhow::anyhow!("the HOME environment variable is not set"))
}

fn data_dirs() -> Vec<PathBuf> {
    let Some(value) = crate::platform::env_dir("XDG_DATA_DIRS") else {
        return vec![
            PathBuf::from("/usr/local/share"),
            PathBuf::from("/usr/share"),
        ];
    };
    env::split_paths(&value)
        .filter(|path| !path.as_os_str().is_empty() && path.is_absolute())
        .collect()
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("{} has no parent directory", path.display()))?;
    let temporary = parent.join(format!(
        ".{}.{}.tmp",
        path.file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_default(),
        std::process::id()
    ));

    fs::write(&temporary, bytes)
        .with_context(|| format!("failed to write {}", temporary.display()))?;
    fs::rename(&temporary, path).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        anyhow::anyhow!("failed to replace {}: {error}", path.display())
    })
}

/// Freedesktop launcher entry shared by the applications menu and autostart.
/// Autostart entries ask the session to start the hidden GUI and stay out of
/// "Open With" lists; menu entries advertise their category instead.
pub(crate) fn desktop_entry(executable: &Path, autostart: bool, start_hidden: bool) -> String {
    let extra = if autostart {
        "X-GNOME-Autostart-enabled=true\nNoDisplay=false\n"
    } else {
        "Categories=Utility;\nX-V-AutoClicker-Managed=true\n"
    };
    let hidden = if autostart && start_hidden {
        " --hidden"
    } else {
        ""
    };
    format!(
        "[Desktop Entry]\nType=Application\nName={NAME}\n\
         Comment=Virtual mouse autoclicker\nExec={}{hidden}\nIcon={ICON_NAME}\n\
         Terminal=false\n{extra}StartupWMClass={APP_ID}\n",
        desktop_quote(executable)
    )
}

fn desktop_quote(path: &Path) -> String {
    let text = path.to_string_lossy();
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        match character {
            '\\' | '"' | '`' | '$' => {
                quoted.push('\\');
                quoted.push(character);
            }
            '%' => {
                // Field codes in the Exec key start with `%`; a literal
                // percent sign has to be written as `%%`.
                quoted.push('%');
                quoted.push('%');
            }
            _ => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_quoting_escapes_special_characters() {
        let quoted = desktop_quote(Path::new("/opt/my app/$bin\"x%y"));
        assert_eq!(quoted, "\"/opt/my app/\\$bin\\\"x%%y\"");
    }

    #[test]
    fn autostart_entry_starts_hidden_only_when_requested() {
        let executable = Path::new("/opt/v-autoclicker/v-autoclicker");
        let hidden = desktop_entry(executable, true, true);
        assert!(hidden.contains("Exec=\"/opt/v-autoclicker/v-autoclicker\" --hidden\n"));
        assert!(hidden.contains("X-GNOME-Autostart-enabled=true"));

        let visible = desktop_entry(executable, true, false);
        assert!(visible.contains("Exec=\"/opt/v-autoclicker/v-autoclicker\"\n"));

        let menu = desktop_entry(executable, false, true);
        assert!(menu.contains("Exec=\"/opt/v-autoclicker/v-autoclicker\"\n"));
        assert!(menu.contains("Categories=Utility;"));
        assert!(menu.contains("X-V-AutoClicker-Managed=true\n"));
        assert!(!menu.contains("X-GNOME-Autostart-enabled"));
        assert!(menu.contains(&format!("StartupWMClass={APP_ID}\n")));
    }

    #[test]
    fn app_id_and_desktop_file_name_stay_in_sync() {
        assert_eq!(APP_ID.matches('.').count(), 3);
        assert!(!APP_ID.contains('/'));
        assert_eq!(desktop_file_name(), format!("{APP_ID}.desktop"));
    }

    #[test]
    fn menu_entry_search_checks_all_xdg_data_directories() {
        let root =
            env::temp_dir().join(format!("v-autoclicker-desktop-test-{}", std::process::id()));
        let user = root.join("user");
        let system = root.join("system");
        fs::create_dir_all(system.join("applications")).unwrap();
        let entry = system.join("applications").join(desktop_file_name());
        fs::write(&entry, "[Desktop Entry]\n").unwrap();

        assert!(find_menu_entry(&[user.clone(), system.clone()]).is_some());
        assert!(find_menu_entry(std::slice::from_ref(&user)).is_none());

        let _ = fs::remove_dir_all(&root);
    }
}
