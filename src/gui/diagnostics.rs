//! Local, read-only diagnostics for the assistant.
//!
//! Nothing here talks to the network or spawns shells. The checks either read
//! environment variables, inspect a few Linux sysfs/procfs paths, or report
//! state already known by the GUI. The collection logic is split from the
//! platform probes so tests can feed synthetic states.

use std::fs;
use std::path::Path;
#[cfg(any(target_os = "linux", test))]
use std::path::PathBuf;

use crate::chat::{DiagnosticItem, DiagnosticKind, DiagnosticLevel};

use super::config;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayInfo {
    pub session: String,
    pub available: bool,
}

/// Snapshot of everything the diagnostic formatter needs. Building it is cheap
/// and never changes app state.
pub struct Runtime {
    pub version: String,
    pub platform: String,
    pub online: bool,
    pub daemon_error: Option<String>,
    pub protocol: u32,
    pub expected_protocol: u32,
    pub clicking: bool,
    pub starting: bool,
    pub hotkey_backend: String,
    pub hotkey_fallback: String,
    pub hotkey_error: Option<String>,
    pub profile: String,
    pub cps: f64,
    pub clicks: u64,
    pub limit: u64,
    pub config_path: String,
    pub config_writable: bool,
    pub display: Option<DisplayInfo>,
    pub uinput_access: Option<bool>,
    pub uinput_module: Option<bool>,
    pub udev_rule: Option<bool>,
    pub input_rule: Option<bool>,
    pub elevated: Option<bool>,
}

pub fn platform_label() -> String {
    format!(
        "{} / {} · GUI {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        if cfg!(feature = "gui") {
            "enabled"
        } else {
            "disabled"
        }
    )
}

pub fn collect(runtime: &Runtime) -> Vec<DiagnosticItem> {
    let mut items = Vec::new();
    items.push(DiagnosticItem {
        level: DiagnosticLevel::Ok,
        kind: DiagnosticKind::Version(runtime.version.clone()),
    });
    items.push(DiagnosticItem {
        level: DiagnosticLevel::Ok,
        kind: DiagnosticKind::Platform(runtime.platform.clone()),
    });

    if let Some(display) = &runtime.display {
        items.push(DiagnosticItem {
            level: if display.available {
                DiagnosticLevel::Ok
            } else {
                DiagnosticLevel::Fail
            },
            kind: DiagnosticKind::Display {
                session: display.session.clone(),
                available: display.available,
            },
        });
    }

    let daemon_level = if !runtime.online {
        DiagnosticLevel::Fail
    } else if runtime.daemon_error.is_some() {
        DiagnosticLevel::Warn
    } else {
        DiagnosticLevel::Ok
    };
    items.push(DiagnosticItem {
        level: daemon_level,
        kind: DiagnosticKind::Daemon {
            online: runtime.online,
            error: runtime.daemon_error.clone(),
        },
    });

    if runtime.online {
        items.push(DiagnosticItem {
            level: if runtime.protocol >= runtime.expected_protocol {
                DiagnosticLevel::Ok
            } else {
                DiagnosticLevel::Fail
            },
            kind: DiagnosticKind::Protocol {
                current: runtime.protocol,
                expected: runtime.expected_protocol,
            },
        });
    }

    let hotkey_level = if runtime.hotkey_error.is_some() {
        DiagnosticLevel::Fail
    } else if !runtime.hotkey_fallback.is_empty() {
        DiagnosticLevel::Warn
    } else {
        DiagnosticLevel::Ok
    };
    items.push(DiagnosticItem {
        level: hotkey_level,
        kind: DiagnosticKind::Hotkey {
            backend: runtime.hotkey_backend.clone(),
            fallback: (!runtime.hotkey_fallback.is_empty())
                .then(|| runtime.hotkey_fallback.clone()),
            error: runtime.hotkey_error.clone(),
        },
    });

    items.push(DiagnosticItem {
        level: DiagnosticLevel::Ok,
        kind: DiagnosticKind::Clicking {
            enabled: runtime.clicking,
            starting: runtime.starting,
        },
    });

    items.push(DiagnosticItem {
        level: DiagnosticLevel::Ok,
        kind: DiagnosticKind::Session {
            profile: runtime.profile.clone(),
            cps: runtime.cps,
            clicks: runtime.clicks,
            limit: runtime.limit,
        },
    });

    if let Some(accessible) = runtime.uinput_access {
        items.push(DiagnosticItem {
            level: if accessible {
                DiagnosticLevel::Ok
            } else {
                DiagnosticLevel::Fail
            },
            kind: DiagnosticKind::UinputAccess { accessible },
        });
    }
    if let Some(loaded) = runtime.uinput_module {
        items.push(DiagnosticItem {
            level: if loaded {
                DiagnosticLevel::Ok
            } else {
                DiagnosticLevel::Warn
            },
            kind: DiagnosticKind::UinputModule { loaded },
        });
    }
    if let Some(present) = runtime.udev_rule {
        items.push(DiagnosticItem {
            level: if present {
                DiagnosticLevel::Ok
            } else {
                DiagnosticLevel::Warn
            },
            kind: DiagnosticKind::UdevRule { present },
        });
    }

    if let Some(present) = runtime.input_rule {
        items.push(DiagnosticItem {
            level: if present {
                DiagnosticLevel::Ok
            } else {
                DiagnosticLevel::Warn
            },
            kind: DiagnosticKind::InputRule { present },
        });
    }

    items.push(DiagnosticItem {
        level: if runtime.config_writable {
            DiagnosticLevel::Ok
        } else {
            DiagnosticLevel::Fail
        },
        kind: DiagnosticKind::Config {
            path: runtime.config_path.clone(),
            writable: runtime.config_writable,
        },
    });

    if let Some(elevated) = runtime.elevated {
        items.push(DiagnosticItem {
            level: if elevated {
                DiagnosticLevel::Ok
            } else {
                DiagnosticLevel::Warn
            },
            kind: DiagnosticKind::Elevation { elevated },
        });
    }

    items
}

pub fn config_status() -> (String, bool) {
    match config::config_path() {
        Ok(path) => {
            let writable = path_writable(&path);
            (path.display().to_string(), writable)
        }
        Err(error) => (format!("unavailable: {error:#}"), false),
    }
}

fn path_writable(path: &Path) -> bool {
    if path.exists() {
        return fs::OpenOptions::new().write(true).open(path).is_ok();
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    if !parent.is_dir() {
        return false;
    }
    let probe = parent.join(format!(".v-autoclicker-write-test-{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(any(target_os = "linux", test))]
pub fn module_loaded_from(modules: &str) -> bool {
    modules
        .lines()
        .any(|line| line.split_whitespace().next() == Some("uinput"))
}

#[cfg(any(target_os = "linux", test))]
pub fn find_udev_rule(directories: &[PathBuf]) -> bool {
    for directory in directories {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.ends_with(".rules") && name.to_ascii_lowercase().contains("uinput") {
                return true;
            }
        }
    }
    false
}

#[cfg(any(target_os = "linux", test))]
pub fn find_input_rule(directories: &[PathBuf]) -> bool {
    for directory in directories {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.ends_with(".rules") {
                continue;
            }
            let Ok(contents) = fs::read_to_string(entry.path()) else {
                continue;
            };
            if contents.contains("ID_INPUT_KEYBOARD")
                && contents.contains("SUBSYSTEM==\"input\"")
                && contents.contains("uaccess")
            {
                return true;
            }
        }
    }
    false
}

#[cfg(target_os = "linux")]
pub type Probes = (
    Option<DisplayInfo>,
    Option<bool>,
    Option<bool>,
    Option<bool>,
    Option<bool>,
);

#[cfg(target_os = "linux")]
pub fn probes() -> Probes {
    use std::env;

    let wayland = env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty());
    let x11 = env::var_os("DISPLAY").is_some_and(|value| !value.is_empty());
    let (session, available) = match (wayland, x11) {
        (true, true) => ("wayland + x11".to_string(), true),
        (true, false) => ("wayland".to_string(), true),
        (false, true) => ("x11".to_string(), true),
        (false, false) => ("headless".to_string(), false),
    };

    let access = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/uinput")
        .is_ok();
    let modules = fs::read_to_string("/proc/modules").unwrap_or_default();
    let module = Path::new("/sys/module/uinput").exists() || module_loaded_from(&modules);
    let rule_dirs = [
        PathBuf::from("/etc/udev/rules.d"),
        PathBuf::from("/usr/lib/udev/rules.d"),
        PathBuf::from("/lib/udev/rules.d"),
        PathBuf::from("/run/udev/rules.d"),
    ];
    let udev = find_udev_rule(&rule_dirs);
    let input_rule = find_input_rule(&rule_dirs);

    (
        Some(DisplayInfo { session, available }),
        Some(access),
        Some(module),
        Some(udev),
        Some(input_rule),
    )
}

#[cfg(not(target_os = "linux"))]
pub type Probes = (
    Option<DisplayInfo>,
    Option<bool>,
    Option<bool>,
    Option<bool>,
    Option<bool>,
);

#[cfg(not(target_os = "linux"))]
pub fn probes() -> Probes {
    (None, None, None, None, None)
}

pub fn elevation_probe() -> Option<bool> {
    if cfg!(windows) {
        Some(crate::platform::is_elevated())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_runtime() -> Runtime {
        Runtime {
            version: "0.15.1".to_string(),
            platform: "linux / x86_64".to_string(),
            online: true,
            daemon_error: None,
            protocol: 10,
            expected_protocol: 10,
            clicking: false,
            starting: false,
            hotkey_backend: "x11".to_string(),
            hotkey_fallback: String::new(),
            hotkey_error: None,
            profile: "Default".to_string(),
            cps: 12.5,
            clicks: 7,
            limit: 100,
            config_path: "/tmp/gui.toml".to_string(),
            config_writable: true,
            display: Some(DisplayInfo {
                session: "x11".to_string(),
                available: true,
            }),
            uinput_access: Some(true),
            uinput_module: Some(true),
            udev_rule: Some(true),
            input_rule: Some(true),
            elevated: None,
        }
    }

    #[test]
    fn hotkey_fallback_is_a_warning() {
        let mut runtime = sample_runtime();
        runtime.hotkey_backend = "evdev".to_string();
        runtime.hotkey_fallback = "desktop portal unavailable".to_string();
        let items = collect(&runtime);
        assert_eq!(
            items
                .iter()
                .find(|item| matches!(item.kind, DiagnosticKind::Hotkey { .. }))
                .map(|item| item.level),
            Some(DiagnosticLevel::Warn)
        );
        assert!(items.iter().all(|item| item.level != DiagnosticLevel::Fail));
    }

    #[test]
    fn healthy_runtime_has_no_warnings_or_failures() {
        let items = collect(&sample_runtime());
        assert!(
            items.iter().all(|item| item.level == DiagnosticLevel::Ok),
            "{items:?}"
        );
        assert!(
            items
                .iter()
                .any(|item| matches!(item.kind, DiagnosticKind::Session { .. }))
        );
    }

    #[test]
    fn broken_environment_reports_failures_and_warnings() {
        let mut runtime = sample_runtime();
        runtime.online = false;
        runtime.hotkey_error = Some("RegisterHotKey failed".to_string());
        runtime.config_writable = false;
        runtime.uinput_access = Some(false);
        runtime.uinput_module = Some(false);
        runtime.udev_rule = Some(false);
        runtime.input_rule = Some(false);
        runtime.display = Some(DisplayInfo {
            session: "headless".to_string(),
            available: false,
        });
        runtime.elevated = Some(false);
        let items = collect(&runtime);
        let level = |predicate: fn(&DiagnosticKind) -> bool| {
            items
                .iter()
                .find(|item| predicate(&item.kind))
                .map(|item| item.level)
        };
        assert_eq!(
            level(|kind| matches!(kind, DiagnosticKind::Daemon { .. })),
            Some(DiagnosticLevel::Fail)
        );
        assert_eq!(
            level(|kind| matches!(kind, DiagnosticKind::Hotkey { .. })),
            Some(DiagnosticLevel::Fail)
        );
        assert_eq!(
            level(|kind| matches!(kind, DiagnosticKind::Config { .. })),
            Some(DiagnosticLevel::Fail)
        );
        assert_eq!(
            level(|kind| matches!(kind, DiagnosticKind::UinputAccess { .. })),
            Some(DiagnosticLevel::Fail)
        );
        assert_eq!(
            level(|kind| matches!(kind, DiagnosticKind::UinputModule { .. })),
            Some(DiagnosticLevel::Warn)
        );
        assert_eq!(
            level(|kind| matches!(kind, DiagnosticKind::UdevRule { .. })),
            Some(DiagnosticLevel::Warn)
        );
        assert_eq!(
            level(|kind| matches!(kind, DiagnosticKind::InputRule { .. })),
            Some(DiagnosticLevel::Warn)
        );
        assert_eq!(
            level(|kind| matches!(kind, DiagnosticKind::Display { .. })),
            Some(DiagnosticLevel::Fail)
        );
        assert_eq!(
            level(|kind| matches!(kind, DiagnosticKind::Elevation { .. })),
            Some(DiagnosticLevel::Warn)
        );
    }

    #[test]
    fn module_and_udev_checks_parse_local_data() {
        assert!(module_loaded_from("uinput 20480 0 - Live 0x0\n"));
        assert!(!module_loaded_from("usbhid 123 0 - Live 0x0\n"));
        assert!(!module_loaded_from("my_uinput 123 0 - Live 0x0\n"));

        let directory = std::env::temp_dir().join(format!(
            "v-autoclicker-diagnostics-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        assert!(!find_udev_rule(std::slice::from_ref(&directory)));
        fs::write(directory.join("99-v-autoclicker-uinput.rules"), "").unwrap();
        assert!(find_udev_rule(std::slice::from_ref(&directory)));
        assert!(!find_input_rule(std::slice::from_ref(&directory)));
        fs::write(
            directory.join("99-v-autoclicker-uinput.rules"),
            "KERNEL==\"uinput\", SUBSYSTEM==\"misc\", TAG+=\"uaccess\"\nKERNEL==\"event*\", SUBSYSTEM==\"input\", ENV{ID_INPUT_KEYBOARD}==\"1\", TAG+=\"uaccess\"\n",
        )
        .unwrap();
        assert!(find_input_rule(std::slice::from_ref(&directory)));
        let _ = fs::remove_dir_all(&directory);
    }
}
