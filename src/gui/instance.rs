//! Single GUI/tray instance for the current user session.
//!
//! A headless daemon has its own lock and can coexist with the window, but a
//! second GUI process must not register a second tray icon. The first process
//! owns the lock and listens on a private local socket; later non-hidden
//! launches wake the existing window through that socket and exit.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use interprocess::local_socket::{Listener, ListenerOptions, Stream, prelude::*};

#[cfg(unix)]
use interprocess::local_socket::GenericFilePath;
#[cfg(windows)]
use interprocess::local_socket::GenericNamespaced;

use crate::platform::{self, InstanceLock};

const ACTIVATE_RETRY: Duration = Duration::from_secs(2);
const ACTIVATE_RETRY_INTERVAL: Duration = Duration::from_millis(25);

#[cfg(unix)]
fn endpoint_name(dir: &Path) -> std::io::Result<interprocess::local_socket::Name<'static>> {
    platform::gui_socket_name(dir)?.to_fs_name::<GenericFilePath>()
}

#[cfg(windows)]
fn endpoint_name(dir: &Path) -> std::io::Result<interprocess::local_socket::Name<'static>> {
    platform::pipe_name_for("v-autoclicker-gui", dir).to_ns_name::<GenericNamespaced>()
}

fn create_listener(dir: &Path) -> std::io::Result<Listener> {
    #[cfg(unix)]
    {
        use interprocess::os::unix::local_socket::ListenerOptionsExt;

        ListenerOptions::new()
            .name(endpoint_name(dir)?)
            .mode(0o600)
            .try_overwrite(true)
            .create_sync()
    }

    #[cfg(windows)]
    {
        ListenerOptions::new()
            .name(endpoint_name(dir)?)
            .create_sync()
    }
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    pending: AtomicBool,
    context: Mutex<Option<egui::Context>>,
}

pub struct GuiInstance {
    _lock: InstanceLock,
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
    dir: PathBuf,
}

impl GuiInstance {
    /// Acquires the GUI lock, or asks the already-running GUI to show itself.
    /// A hidden autostart launch never pops up an existing window.
    pub fn acquire(start_hidden: bool) -> Result<Option<Self>> {
        let dir =
            platform::ensure_instance_dir().context("failed to prepare the runtime directory")?;
        Self::acquire_in(&dir, start_hidden)
    }

    fn acquire_in(dir: &Path, start_hidden: bool) -> Result<Option<Self>> {
        let Some(lock) = InstanceLock::acquire_in(dir, "gui.lock")? else {
            if !start_hidden {
                activate_existing(dir);
            }
            return Ok(None);
        };

        let listener =
            create_listener(dir).context("failed to create the GUI activation socket")?;
        let shared = Arc::new(Shared::default());
        let thread_shared = shared.clone();
        let handle = thread::Builder::new()
            .name("v-autoclicker-activate".to_string())
            .spawn(move || server_loop(thread_shared, listener))
            .context("failed to start the GUI activation listener")?;

        Ok(Some(Self {
            _lock: lock,
            shared,
            handle: Some(handle),
            dir: dir.to_path_buf(),
        }))
    }

    pub fn register_context(&self, ctx: &egui::Context) {
        *self.shared.context.lock().unwrap() = Some(ctx.clone());
        if self.shared.pending.swap(false, Ordering::AcqRel) {
            activate(ctx);
        }
    }
}

impl Drop for GuiInstance {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        // Keep the wake connection open until the listener has accepted it;
        // Windows drops a connection that closes before `accept` sees it.
        let wake_stream = endpoint_name(&self.dir)
            .ok()
            .and_then(|name| Stream::connect(name).ok());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        drop(wake_stream);
        *self.shared.context.lock().unwrap() = None;
        #[cfg(unix)]
        if let Ok(path) = platform::gui_socket_name(&self.dir) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn server_loop(shared: Arc<Shared>, listener: Listener) {
    loop {
        match listener.accept() {
            Ok(mut stream) => {
                if shared.stop.load(Ordering::Acquire) {
                    break;
                }
                request_show(&shared);
                // Unblocks the launching process only after the wake request
                // was consumed, so a quick channel race cannot lose it.
                let _ = stream.write_all(b"OK\n");
                let _ = stream.flush();
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

fn request_show(shared: &Shared) {
    shared.pending.store(true, Ordering::Release);
    let context = shared.context.lock().unwrap().clone();
    if let Some(ctx) = context {
        shared.pending.store(false, Ordering::Release);
        activate(&ctx);
    }
}

fn activate(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

fn activate_existing(dir: &Path) {
    let Ok(name) = endpoint_name(dir) else {
        return;
    };
    let deadline = Instant::now() + ACTIVATE_RETRY;
    loop {
        if let Ok(mut stream) = Stream::connect(name.clone()) {
            let _ = stream.set_recv_timeout(Some(Duration::from_millis(500)));
            let mut reply = [0u8; 3];
            if stream.read_exact(&mut reply).is_ok() {
                return;
            }
        }
        if Instant::now() >= deadline {
            return;
        }
        thread::sleep(ACTIVATE_RETRY_INTERVAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::AtomicU64;

    static NEXT_DIR: AtomicU64 = AtomicU64::new(1);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "v-autoclicker-gui-instance-{}-{id}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn second_visible_launch_wakes_primary_and_reuses_lock_after_exit() {
        let dir = TestDir::new();
        let first = GuiInstance::acquire_in(&dir.0, false)
            .unwrap()
            .expect("first GUI owns the lock");

        assert!(
            GuiInstance::acquire_in(&dir.0, false).unwrap().is_none(),
            "second GUI must not start another tray"
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        while !first.shared.pending.load(Ordering::Acquire) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            first.shared.pending.load(Ordering::Acquire),
            "second launch must signal the existing GUI"
        );

        let ctx = egui::Context::default();
        first.register_context(&ctx);
        assert!(!first.shared.pending.load(Ordering::Acquire));

        drop(first);
        let restarted = GuiInstance::acquire_in(&dir.0, false)
            .unwrap()
            .expect("lock is released when the GUI exits");
        drop(restarted);
    }

    #[test]
    fn hidden_launch_exits_without_waking_existing_window() {
        let dir = TestDir::new();
        let first = GuiInstance::acquire_in(&dir.0, false)
            .unwrap()
            .expect("first GUI owns the lock");
        assert!(
            GuiInstance::acquire_in(&dir.0, true).unwrap().is_none(),
            "hidden launch must not open a second GUI"
        );
        assert!(
            !first.shared.pending.load(Ordering::Acquire),
            "hidden autostart must not pop up the existing window"
        );
    }
}
