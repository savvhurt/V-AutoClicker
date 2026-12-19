mod app;
pub(crate) mod config;
mod diagnostics;
mod profiles;
mod theme;
#[cfg(windows)]
mod tray;
mod widgets;
mod worker;

pub use app::run;
pub use config::{CliProfileInfo, cli_profile_list, cli_profile_settings};
