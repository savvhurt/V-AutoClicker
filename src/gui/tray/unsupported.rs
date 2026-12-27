//! Tray stub used on targets without a native backend.
//!
//! Keeping the same surface as the Windows and Linux modules lets the GUI use
//! one tray implementation without platform conditionals everywhere. Starting
//! the icon fails with a readable error, so the setting is turned off cleanly.

use anyhow::{Result, bail};

use crate::i18n::Lang;

pub struct Tray;

impl Tray {
    pub fn start(_ctx: egui::Context, _lang: Lang, _id: u64) -> Result<Self> {
        bail!("the system tray is not supported on this platform")
    }
}

pub(super) fn language_changed() {}

pub(super) fn snapshot_changed() {}

pub(super) fn show_window() {}

pub(super) fn force_close() {}
