use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::state::{Button, ClickMode, Point, Settings};

#[derive(Parser, Debug)]
#[command(
    name = "v-autoclicker",
    version,
    about = "Fast virtual-mouse autoclicker for Linux and Windows",
    long_about = None
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Click in the foreground until Ctrl+C
    Run(RunArgs),
    /// Run the control daemon (usually started automatically by `toggle`/`on`)
    Daemon(DaemonArgs),
    /// Toggle clicking on or off, starting the daemon if necessary
    Toggle,
    /// Enable clicking with the supplied settings
    On(OnArgs),
    /// Pause clicking while keeping the current session and timer
    Pause,
    /// Resume a paused session
    Resume,
    /// Disable clicking
    Off,
    /// Print daemon state and measured click rate
    Status(StatusArgs),
    /// List click profiles from gui.toml
    Profiles(ProfilesArgs),
    /// Back up gui.toml and backgrounds to a folder
    Backup(BackupArgs),
    /// Restore gui.toml and backgrounds from a backup folder
    Restore(BackupArgs),
    /// Stop the daemon and release the mouse button
    Quit,
}

#[derive(Args, Debug)]
pub struct BackupArgs {
    /// Folder that contains (backup) or receives (restore) gui.toml and backgrounds
    #[arg(value_name = "DIR")]
    pub path: PathBuf,
}

#[derive(Args, Debug)]
pub struct StatusArgs {
    /// Print the status as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct ProfilesArgs {
    /// Print the list as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug, Clone)]
pub struct ClickArgs {
    /// Load every click setting from a profile in gui.toml
    #[arg(
        long,
        value_name = "NAME",
        conflicts_with_all = [
            "cps",
            "button",
            "hold_ms",
            "jitter_pct",
            "limit",
            "delay_ms",
            "multi_click",
            "x",
            "y",
            "spread_px",
            "hold_button"
        ]
    )]
    pub profile: Option<String>,

    /// Target clicks per second (0.2 - 1000)
    #[arg(long, default_value_t = 50.0, value_name = "N")]
    pub cps: f64,

    /// Mouse button to click
    #[arg(long, value_enum, default_value_t = ButtonArg::Left)]
    pub button: ButtonArg,

    /// How long the button stays pressed, in milliseconds
    #[arg(long, default_value_t = 10.0, value_name = "MS")]
    pub hold_ms: f64,

    /// Randomize each interval by +/- PCT percent
    #[arg(long, default_value_t = 0.0, value_name = "PCT")]
    pub jitter_pct: f64,

    /// Stop after N clicks in the session (0 means unlimited)
    #[arg(long, default_value_t = 0, value_name = "N")]
    pub limit: u64,

    /// Wait MS milliseconds before the first click (0 - 10000)
    #[arg(long, default_value_t = 0.0, value_name = "MS")]
    pub delay_ms: f64,

    /// Clicks per pulse: 1, 2 (double) or 3 (triple)
    #[arg(long, default_value_t = 1, value_name = "N", value_parser = clap::value_parser!(u8).range(1..=3))]
    pub multi_click: u8,

    /// Random pixel offset around each target (Point, Sequence and Random)
    #[arg(long, default_value_t = 0, value_name = "PX")]
    pub spread_px: u32,

    /// Click at this X coordinate instead of the current cursor position
    #[arg(long, value_name = "X", requires = "y", conflicts_with = "hold_button")]
    pub x: Option<i32>,

    /// Click at this Y coordinate instead of the current cursor position
    #[arg(long, value_name = "Y", requires = "x", conflicts_with = "hold_button")]
    pub y: Option<i32>,

    /// Press the button once and keep it down until clicking is toggled off
    #[arg(long, conflicts_with_all = ["x", "y"])]
    pub hold_button: bool,
}

#[derive(Args, Debug)]
pub struct RunArgs {
    #[command(flatten)]
    pub click: ClickArgs,

    /// Stop automatically after SECS seconds (useful for testing)
    #[arg(long, value_name = "SECS")]
    pub duration_secs: Option<f64>,
}

#[derive(Args, Debug)]
pub struct OnArgs {
    #[command(flatten)]
    pub click: ClickArgs,

    /// Stop automatically after SECS seconds
    #[arg(long, value_name = "SECS")]
    pub duration_secs: Option<f64>,
}

#[derive(Args, Debug)]
pub struct DaemonArgs {
    /// Global toggle hotkey on Windows and Linux/X11, e.g. ctrl+alt+c, f8 or shift+space
    #[arg(long, default_value = "ctrl+alt+c", value_name = "COMBO")]
    pub hotkey: String,

    /// Global hold-to-click hotkey on Windows and Linux/X11 (empty disables it)
    #[arg(long, value_name = "COMBO")]
    pub hold_hotkey: Option<String>,

    /// Start the daemon in the background and return
    #[arg(long)]
    pub detach: bool,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
pub enum ButtonArg {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

impl From<ButtonArg> for Button {
    fn from(value: ButtonArg) -> Self {
        match value {
            ButtonArg::Left => Self::Left,
            ButtonArg::Right => Self::Right,
            ButtonArg::Middle => Self::Middle,
            ButtonArg::Back => Self::Back,
            ButtonArg::Forward => Self::Forward,
        }
    }
}

pub fn duration_from_secs(seconds: f64) -> Result<Duration> {
    if !seconds.is_finite() || seconds <= 0.0 {
        anyhow::bail!("duration must be a positive number");
    }
    Duration::try_from_secs_f64(seconds).map_err(|_| anyhow::anyhow!("duration is too large"))
}

impl ClickArgs {
    pub fn to_settings(&self) -> Result<Settings> {
        if let Some(name) = &self.profile {
            #[cfg(feature = "gui")]
            {
                return crate::gui::cli_profile_settings(name);
            }
            #[cfg(not(feature = "gui"))]
            {
                let _ = name;
                anyhow::bail!("--profile requires a build with the gui feature");
            }
        }

        let target = match (self.x, self.y) {
            (Some(x), Some(y)) => Some(Point::new(x, y)),
            (None, None) => None,
            _ => anyhow::bail!("--x and --y must be supplied together"),
        };

        Ok(
            Settings::new(self.cps, self.button.into(), self.hold_ms, self.jitter_pct)?
                .with_limit(self.limit)?
                .with_delay_ms(self.delay_ms)?
                .with_multi_click(self.multi_click)?
                .with_spread_px(self.spread_px)?
                .with_target(target)?
                .with_mode(if self.hold_button {
                    ClickMode::Hold
                } else if target.is_some() {
                    ClickMode::Point
                } else {
                    ClickMode::Cursor
                }),
        )
    }

    pub fn to_wire_command(&self) -> Result<String> {
        let settings = self.to_settings()?;
        Ok(settings.to_wire_command("ON"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_accepts_a_duration_and_a_profile() {
        let cli = Cli::try_parse_from([
            "v-autoclicker",
            "on",
            "--duration-secs",
            "30",
            "--profile",
            "gaming",
        ])
        .unwrap();

        match cli.command {
            Command::On(args) => {
                assert_eq!(args.duration_secs, Some(30.0));
                assert_eq!(args.click.profile.as_deref(), Some("gaming"));
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn run_accepts_a_profile_too() {
        let cli = Cli::try_parse_from(["v-autoclicker", "run", "--profile", "default"]).unwrap();
        match cli.command {
            Command::Run(args) => assert_eq!(args.click.profile.as_deref(), Some("default")),
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn a_profile_cannot_be_mixed_with_click_flags() {
        for flags in [
            vec!["--cps", "12"],
            vec!["--button", "right"],
            vec!["--hold-ms", "20"],
            vec!["--jitter-pct", "5"],
            vec!["--limit", "10"],
            vec!["--delay-ms", "100"],
            vec!["--multi-click", "2"],
            vec!["--spread-px", "20"],
            vec!["--x", "10", "--y", "20"],
            vec!["--hold-button"],
        ] {
            let mut args = vec!["v-autoclicker", "on", "--profile", "gaming"];
            args.extend_from_slice(&flags);
            assert!(
                Cli::try_parse_from(args).is_err(),
                "--profile must conflict with {flags:?}"
            );
        }
    }

    #[test]
    fn status_and_profiles_accept_the_json_flag() {
        let cli = Cli::try_parse_from(["v-autoclicker", "status", "--json"]).unwrap();
        assert!(matches!(cli.command, Command::Status(args) if args.json));

        let cli = Cli::try_parse_from(["v-autoclicker", "profiles", "--json"]).unwrap();
        assert!(matches!(cli.command, Command::Profiles(args) if args.json));
    }

    #[test]
    fn backup_and_restore_take_a_directory() {
        let backup = Cli::try_parse_from(["v-autoclicker", "backup", "/tmp/backup"]).unwrap();
        match backup.command {
            Command::Backup(args) => assert_eq!(args.path, std::path::Path::new("/tmp/backup")),
            other => panic!("unexpected command: {other:?}"),
        }
        let restore = Cli::try_parse_from(["v-autoclicker", "restore", "/tmp/backup"]).unwrap();
        match restore.command {
            Command::Restore(args) => assert_eq!(args.path, std::path::Path::new("/tmp/backup")),
            other => panic!("unexpected command: {other:?}"),
        }
        assert!(Cli::try_parse_from(["v-autoclicker", "backup"]).is_err());
    }

    #[test]
    fn duration_validation_rejects_non_positive_values() {
        for value in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(
                duration_from_secs(value).is_err(),
                "{value} must be rejected"
            );
        }
        assert_eq!(
            duration_from_secs(1.5).unwrap(),
            Duration::from_millis(1500)
        );
    }

    #[test]
    fn cli_accepts_side_buttons_and_spread() {
        let cli = Cli::try_parse_from([
            "v-autoclicker",
            "on",
            "--button",
            "back",
            "--spread-px",
            "12",
        ])
        .unwrap();
        match cli.command {
            Command::On(args) => {
                let settings = args.click.to_settings().unwrap();
                assert_eq!(settings.button, Button::Back);
                assert_eq!(settings.spread_px, 12);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let cli = Cli::try_parse_from(["v-autoclicker", "on", "--button", "forward"]).unwrap();
        match cli.command {
            Command::On(args) => {
                assert_eq!(args.click.to_settings().unwrap().button, Button::Forward);
            }
            other => panic!("unexpected command: {other:?}"),
        }
        assert!(
            Cli::try_parse_from(["v-autoclicker", "on", "--spread-px", "501"]).is_ok(),
            "raw CLI parsing passes values through; validation rejects them later"
        );
        let cli = Cli::try_parse_from(["v-autoclicker", "on", "--spread-px", "501"]).unwrap();
        match cli.command {
            Command::On(args) => assert!(args.click.to_settings().is_err()),
            other => panic!("unexpected command: {other:?}"),
        }
    }
}
