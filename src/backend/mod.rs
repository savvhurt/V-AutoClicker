use std::sync::OnceLock;

use anyhow::Result;

use crate::state::{Button, KeyCombo, Point};

/// Bounding box of the whole virtual desktop in physical pixels. The origin can
/// be negative when a secondary monitor sits left of or above the primary one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl ScreenBounds {
    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }
}

pub trait Backend: Send {
    fn press(&mut self, button: Button) -> Result<()>;
    fn release(&mut self, button: Button) -> Result<()>;

    /// Move the system cursor to a fixed desktop position. Backends that
    /// cannot do this keep the default implementation and the scheduler stops
    /// the session with a readable error.
    fn move_to(&mut self, _point: Point) -> Result<()> {
        anyhow::bail!("clicking at a fixed point is not supported on this platform")
    }

    fn supports_target(&self) -> bool {
        false
    }

    /// Press a key together with its modifiers.
    fn press_key(&mut self, _key: KeyCombo) -> Result<()> {
        anyhow::bail!("sending keys is not supported on this platform")
    }

    fn release_key(&mut self, _key: KeyCombo) -> Result<()> {
        anyhow::bail!("sending keys is not supported on this platform")
    }

    fn supports_keys(&self) -> bool {
        false
    }

    /// Size of the desktop used by the random mode. Backends that cannot warp
    /// the cursor keep the default implementation.
    fn screen_bounds(&mut self) -> Result<ScreenBounds> {
        anyhow::bail!("random clicking is not supported on this platform")
    }
}

pub fn target_supported() -> bool {
    // The display server and environment do not change while the process is
    // running, so probe them once instead of on every click or repaint.
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(platform_target_supported)
}

#[cfg(windows)]
fn platform_target_supported() -> bool {
    true
}

#[cfg(target_os = "linux")]
fn platform_target_supported() -> bool {
    linux::target_supported()
}

#[cfg(not(any(target_os = "linux", windows)))]
fn platform_target_supported() -> bool {
    false
}

/// Centre of the desktop in physical pixels.
pub fn screen_center() -> Result<Point> {
    #[cfg(windows)]
    {
        win::screen_center()
    }

    #[cfg(target_os = "linux")]
    {
        linux::screen_center()
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        anyhow::bail!("the screen size is not available on this platform")
    }
}

/// Centre of the window the user was looking at before the GUI took focus.
pub fn active_window_center() -> Result<Point> {
    #[cfg(windows)]
    {
        win::active_window_center()
    }

    #[cfg(target_os = "linux")]
    {
        linux::active_window_center()
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        anyhow::bail!("window targeting is not available on this platform")
    }
}

pub fn cursor_position() -> Result<Point> {
    #[cfg(windows)]
    {
        win::cursor_position()
    }

    #[cfg(target_os = "linux")]
    {
        linux::cursor_position()
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        anyhow::bail!("the cursor position is not available on this platform")
    }
}

/// Wait for the next mouse click anywhere on the desktop and return the
/// cursor position at the moment of the click. `Ok(None)` means the user
/// cancelled the capture with Escape.
pub fn capture_point() -> Result<Option<Point>> {
    #[cfg(windows)]
    {
        win::capture_point()
    }

    #[cfg(target_os = "linux")]
    {
        linux::capture_point()
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        anyhow::bail!("picking a point is not available on this platform")
    }
}

pub fn create() -> Result<Box<dyn Backend>> {
    #[cfg(target_os = "linux")]
    {
        Ok(Box::new(linux::LinuxBackend::new()?))
    }

    #[cfg(windows)]
    {
        Ok(Box::new(win::WindowsBackend))
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        anyhow::bail!("this platform is not supported (Linux and Windows only)")
    }
}

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(windows)]
pub mod win;
