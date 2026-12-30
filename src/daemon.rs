use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::backend;
use crate::cli::{DaemonArgs, RunArgs, duration_from_secs};
use crate::ipc;
use crate::platform;
use crate::scheduler;
use crate::state::{Settings, SharedState};

pub fn run_foreground(args: RunArgs) -> Result<()> {
    let settings = args.click.to_settings()?;
    let duration = args.duration_secs.map(duration_from_secs).transpose()?;

    let _timer = platform::timer_resolution();
    let backend = backend::create()?;
    let shared = Arc::new(SharedState::new(settings, true));

    install_ctrlc(shared.clone(), true)?;

    if let Some(duration) = duration {
        let shared = shared.clone();
        thread::spawn(move || {
            thread::sleep(duration);
            shared.quit();
        });
    }

    let started = Instant::now();
    scheduler::run(shared.clone(), backend);
    let elapsed = started.elapsed().max(Duration::from_millis(1));
    let clicks = shared.total_clicks();

    println!(
        "{clicks} clicks in {:.2}s ({:.1} clicks/s average)",
        elapsed.as_secs_f64(),
        clicks as f64 / elapsed.as_secs_f64()
    );

    Ok(())
}

pub fn run_daemon(args: DaemonArgs) -> Result<()> {
    let native_hotkeys = backend::hotkey_supported();
    let hotkey: Option<crate::hotkey::Hotkey> = if native_hotkeys {
        Some(crate::hotkey::Hotkey::parse(&args.hotkey)?)
    } else {
        None
    };
    let hold_hotkey: Option<crate::hotkey::Hotkey> = if native_hotkeys {
        args.hold_hotkey
            .as_deref()
            .filter(|combo| !combo.trim().is_empty())
            .map(crate::hotkey::Hotkey::parse)
            .transpose()?
    } else {
        None
    };
    let hotkey_combo = hotkey
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_else(|| args.hotkey.clone());
    let hold_combo = hold_hotkey
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            if native_hotkeys {
                String::new()
            } else {
                args.hold_hotkey.clone().unwrap_or_default()
            }
        });

    if args.detach {
        if ipc::send("STATUS").is_ok() {
            if native_hotkeys {
                apply_hotkey_to_running_daemon(&hotkey_combo, &hold_combo)?;
            }
            println!("v-autoclicker: daemon is running");
            return Ok(());
        }

        let mut child_args = vec![
            String::from("daemon"),
            String::from("--hotkey"),
            hotkey_combo.clone(),
        ];
        if !hold_combo.is_empty() {
            child_args.push(String::from("--hold-hotkey"));
            child_args.push(hold_combo.clone());
        }
        platform::spawn_daemon(&child_args)?;

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if ipc::send("STATUS").is_ok() {
                println!("v-autoclicker: daemon is running");
                return Ok(());
            }
            thread::sleep(Duration::from_millis(10));
        }

        bail!(
            "the daemon did not start; run `v-autoclicker daemon` in a terminal to see the error"
        );
    }

    let Some(_lock) = platform::InstanceLock::acquire()? else {
        if native_hotkeys {
            apply_hotkey_to_running_daemon(&hotkey_combo, &hold_combo)?;
        } else {
            eprintln!("v-autoclicker: another daemon is already running");
        }
        return Ok(());
    };

    let _timer = platform::timer_resolution();
    let backend = backend::create()?;
    let shared = Arc::new(SharedState::new(Settings::default(), false));
    shared.set_hotkey_requested(hotkey_combo.clone());
    if !hold_combo.is_empty() {
        shared.set_hold_hotkey_requested(hold_combo.clone());
    }
    let listener = ipc::create_listener().context("failed to create the control socket")?;

    #[cfg(target_os = "linux")]
    if !native_hotkeys && backend::linux::is_wayland() {
        shared.set_hotkey_backend("compositor");
        shared.set_hotkey_fallback(backend::linux::manual_hotkey_reason());
    }

    if native_hotkeys {
        if let Some(toggle) = hotkey {
            match backend::spawn_hotkey(shared.clone(), toggle, hold_hotkey) {
                Ok(()) => {
                    let backend = shared.status().hotkey_backend;
                    let suffix = if backend.is_empty() {
                        String::new()
                    } else {
                        format!(" ({backend})")
                    };
                    if hold_combo.is_empty() {
                        eprintln!(
                            "v-autoclicker: daemon ready, global hotkey: {hotkey_combo}{suffix}"
                        );
                    } else {
                        eprintln!(
                            "v-autoclicker: daemon ready, global hotkeys: {hotkey_combo} / hold {hold_combo}{suffix}"
                        );
                    }
                    let fallback = shared.status().hotkey_fallback;
                    if !fallback.is_empty() {
                        eprintln!("v-autoclicker: hotkey fallback: {fallback}");
                    }
                }
                Err(error) => {
                    eprintln!("v-autoclicker: warning: {error:#}");
                    shared.set_hotkey_backend("compositor");
                    shared.set_hotkey_fallback(format!("{error:#}"));
                    shared.set_hotkey_error(format!("{error:#}"));
                }
            }
        }
    }

    let scheduler_shared = shared.clone();
    let scheduler_thread = thread::Builder::new()
        .name("clicker".to_string())
        .spawn(move || scheduler::run(scheduler_shared, backend))
        .context("failed to spawn the clicker thread")?;

    let server_shared = shared.clone();
    let server_thread = thread::Builder::new()
        .name("ipc".to_string())
        .spawn(move || ipc::serve(listener, server_shared))
        .context("failed to spawn the IPC thread")?;

    install_ctrlc(shared.clone(), false)?;

    #[cfg(not(windows))]
    if !native_hotkeys {
        eprintln!(
            "v-autoclicker: daemon ready; bind `v-autoclicker toggle` to a compositor shortcut (niri: Mod+Alt+C). --hotkey is ignored on Linux"
        );
    }

    shared.wait_for_quit();

    // The IPC thread blocks in `accept`, so the quit flag alone would leave it
    // asleep until the next command arrives. A short self-connection wakes it;
    // retry briefly in case it is still finishing the previous request.
    for _ in 0..20 {
        if server_thread.is_finished() {
            break;
        }
        let _ = ipc::connect();
        thread::sleep(Duration::from_millis(5));
    }

    if let Err(error) = scheduler_thread.join() {
        eprintln!("v-autoclicker: clicker thread panicked: {error:?}");
    }
    let _ = server_thread.join();

    Ok(())
}

fn apply_hotkey_to_running_daemon(combo: &str, hold_combo: &str) -> Result<()> {
    let response = ipc::send(&format!("HOTKEY {combo}"))
        .context("another daemon is running, but it did not accept the hotkey change")?;
    ipc::ensure_ok(&response)?;
    println!("v-autoclicker: hotkey set to {combo}");

    let response = ipc::send(&format!(
        "HOLD_HOTKEY {}",
        if hold_combo.is_empty() {
            "none"
        } else {
            hold_combo
        }
    ))
    .context("another daemon is running, but it did not accept the hold hotkey change")?;
    ipc::ensure_ok(&response)?;
    if !hold_combo.is_empty() {
        println!("v-autoclicker: hold hotkey set to {hold_combo}");
    }
    Ok(())
}

fn install_ctrlc(shared: Arc<SharedState>, required: bool) -> Result<()> {
    if let Err(error) = ctrlc::set_handler(move || shared.quit()) {
        if required {
            bail!("failed to install the Ctrl+C handler: {error}");
        }
        eprintln!("v-autoclicker: warning: Ctrl+C handler not installed: {error}");
    }
    Ok(())
}
