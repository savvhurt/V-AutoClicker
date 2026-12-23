//! Click profiles, built-in presets and portable profile files.
//!
//! A profile only carries click parameters. Theme, language and hotkeys stay
//! global, so switching profiles never changes how the window looks or how the
//! global shortcut works.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::i18n::Key;
use crate::state::Settings;

use super::config::PersistedClickSettings;

pub const MAX_PROFILE_NAME_CHARS: usize = 40;
const MAX_IMPORT_BYTES: u64 = 1024 * 1024;
const PROFILE_FORMAT: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Default,
}

impl Preset {
    pub const ALL: [Self; 1] = [Self::Default];

    pub fn id(self) -> &'static str {
        match self {
            Self::Default => "default",
        }
    }

    /// Older releases shipped `precise`, `fast` and `double` presets. They are
    /// gone now, so their names decode to the default preset instead of
    /// invalidating a saved config.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "default" | "normal" | "обычный" | "precise" | "accurate" | "точный" | "fast"
            | "rapid" | "быстрый" | "double" | "doubleclick" | "double-click" | "двойной" => {
                Some(Self::Default)
            }
            _ => None,
        }
    }

    pub fn label_key(self) -> Key {
        match self {
            Self::Default => Key::ProfilePresetDefault,
        }
    }

    pub fn settings(self) -> Settings {
        match self {
            Self::Default => Settings::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub settings: Settings,
}

impl Profile {
    pub fn new(name: impl Into<String>, settings: Settings) -> Self {
        Self {
            name: name.into(),
            settings,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActiveProfile {
    Preset(Preset),
    User(String),
}

impl ActiveProfile {
    pub fn encode(&self) -> String {
        match self {
            Self::Preset(preset) => format!("preset:{}", preset.id()),
            Self::User(name) => format!("user:{name}"),
        }
    }

    pub fn decode(raw: &str, profiles: &[Profile]) -> Self {
        let raw = raw.trim();
        let explicit = raw
            .strip_prefix("preset:")
            .and_then(Preset::parse)
            .map(Self::Preset)
            .or_else(|| {
                raw.strip_prefix("user:")
                    .and_then(|name| find_user(name, profiles))
                    .map(|name| Self::User(name.to_string()))
            });
        if let Some(active) = explicit {
            return active;
        }

        // 0.9.x stored the active profile as a bare name. Keep those configs
        // usable, then fall back to the default preset for anything unknown.
        if let Some(profile) = profiles
            .iter()
            .find(|profile| profile.name.eq_ignore_ascii_case(raw))
        {
            return Self::User(profile.name.clone());
        }
        if let Some(preset) = Preset::parse(raw) {
            return Self::Preset(preset);
        }
        Self::Preset(Preset::Default)
    }
}

fn find_user<'a>(name: &str, profiles: &'a [Profile]) -> Option<&'a str> {
    profiles
        .iter()
        .find(|profile| profile.name.eq_ignore_ascii_case(name.trim()))
        .map(|profile| profile.name.as_str())
}

/// Append ` (2)`, ` (3)`, ... until the name is free.
pub fn unique_name(base: &str, profiles: &[Profile]) -> String {
    let base = base.trim();
    let base = if base.is_empty() { "Profile" } else { base };
    let taken = |name: &str| {
        profiles
            .iter()
            .any(|profile| profile.name.eq_ignore_ascii_case(name))
    };

    if !taken(base) {
        return base.to_string();
    }
    for index in 2..=9999 {
        let candidate = format!("{base} ({index})");
        if !taken(&candidate) {
            return candidate;
        }
    }
    format!("{base} (copy)")
}

/// Like [`unique_name`], but also avoids names reserved by built-in presets
/// (for example the localized “Default” label). Used for generated names such
/// as Save as, Duplicate and Import.
pub fn unique_profile_name(
    base: &str,
    profiles: &[Profile],
    reserved: impl Fn(&str) -> bool,
) -> String {
    let name = unique_name(base, profiles);
    if reserved(&name) {
        unique_name(&format!("{name} (2)"), profiles)
    } else {
        name
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameError {
    Empty,
    TooLong,
    Taken,
    Reserved,
    Missing,
}

/// Validates a user-chosen profile name. `ignore` skips the profile being
/// renamed so a case-only rename remains possible. `reserved` rejects names
/// used by built-in presets (including their localized labels).
pub fn validate_new_name(
    name: &str,
    profiles: &[Profile],
    ignore: Option<&str>,
    reserved: impl Fn(&str) -> bool,
) -> Result<String, NameError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if name.chars().count() > MAX_PROFILE_NAME_CHARS {
        return Err(NameError::TooLong);
    }
    if reserved(name) {
        return Err(NameError::Reserved);
    }
    let taken = profiles.iter().any(|profile| {
        !ignore.is_some_and(|original| profile.name.eq_ignore_ascii_case(original))
            && profile.name.eq_ignore_ascii_case(name)
    });
    if taken {
        return Err(NameError::Taken);
    }
    Ok(name.to_string())
}

/// Renames a saved user profile in place, updating the active reference when
/// it points at the renamed profile. The profile's stored click settings are
/// left untouched so unsaved draft changes are not persisted by a rename.
pub fn rename(
    profiles: &mut [Profile],
    active: &mut ActiveProfile,
    original: &str,
    name: &str,
    reserved: impl Fn(&str) -> bool,
) -> Result<String, NameError> {
    let new_name = validate_new_name(name, profiles, Some(original), reserved)?;
    let Some(profile) = profiles
        .iter_mut()
        .find(|profile| profile.name.eq_ignore_ascii_case(original))
    else {
        return Err(NameError::Missing);
    };
    let old_name = profile.name.clone();
    profile.name.clone_from(&new_name);
    if let ActiveProfile::User(active_name) = active {
        if active_name.eq_ignore_ascii_case(&old_name) {
            *active_name = new_name.clone();
        }
    }
    Ok(new_name)
}

/// A portable profile file. The nested `[settings]` table keeps it readable
/// and leaves room for future metadata.
#[derive(Debug, Serialize, Deserialize)]
struct ProfileFile {
    #[serde(default = "default_format")]
    format: u32,
    #[serde(default)]
    name: String,
    settings: PersistedClickSettings,
}

fn default_format() -> u32 {
    PROFILE_FORMAT
}

pub fn export_file(path: &Path, name: &str, settings: &Settings) -> Result<PathBuf> {
    let path = prepare_export_path(path.to_path_buf(), name);
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("{} has no parent directory", path.display()))?;
    if !parent.as_os_str().is_empty() && !parent.is_dir() {
        anyhow::bail!("folder {} does not exist", parent.display());
    }

    let file = ProfileFile {
        format: PROFILE_FORMAT,
        name: name.trim().to_string(),
        settings: PersistedClickSettings::new(settings),
    };
    let text = toml::to_string_pretty(&file).context("failed to serialize the profile")?;
    fs::write(&path, text).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(path)
}

pub fn import_file(path: &Path) -> Result<Profile> {
    let metadata =
        fs::metadata(path).with_context(|| format!("failed to read {}", path.display()))?;
    if metadata.len() > MAX_IMPORT_BYTES {
        anyhow::bail!("the file is larger than 1 MiB");
    }
    let text =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let file: ProfileFile = toml::from_str(&text).context("the file is not a valid profile")?;
    if file.format > PROFILE_FORMAT {
        anyhow::bail!("unsupported profile format {}", file.format);
    }

    let name = if file.name.trim().is_empty() {
        path.file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("Profile")
            .to_string()
    } else {
        file.name.trim().to_string()
    };
    if name.chars().count() > MAX_PROFILE_NAME_CHARS {
        anyhow::bail!("the profile name is longer than {MAX_PROFILE_NAME_CHARS} characters");
    }

    Ok(Profile::new(
        name,
        file.settings
            .to_settings()
            .context("the profile has invalid click settings")?,
    ))
}

/// Turn user input into an absolute-ish export path. A directory is completed
/// with a safe file name, and a missing extension becomes `.toml`.
pub fn resolve_text_path(text: &str, name: &str) -> Result<PathBuf> {
    let text = text.trim();
    if text.is_empty() {
        anyhow::bail!("the file path is empty");
    }
    let path = expand_path(text);
    Ok(prepare_export_path(path, name))
}

fn prepare_export_path(path: PathBuf, name: &str) -> PathBuf {
    let mut path = if path.is_dir() {
        path.join(file_name(name))
    } else {
        path
    };
    if path.extension().is_none() {
        path.set_extension("toml");
    }
    path
}

pub(crate) fn expand_path(text: &str) -> PathBuf {
    let home = crate::platform::home_dir();
    if text == "~" {
        return home.unwrap_or_else(|| PathBuf::from(text));
    }
    if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
        if let Some(home) = home {
            return home.join(rest);
        }
    }
    PathBuf::from(text)
}

/// Suggested `~/Documents/<name>.toml`, falling back to the home directory or
/// the current directory when Documents does not exist.
pub fn default_export_path(name: &str) -> PathBuf {
    let base = crate::platform::home_dir()
        .map(|home| {
            let documents = home.join("Documents");
            if documents.is_dir() { documents } else { home }
        })
        .or_else(|| env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(file_name(name))
}

pub fn file_name(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    let mut previous_dash = false;
    for character in name.chars() {
        let invalid = character.is_control()
            || character.is_whitespace()
            || matches!(
                character,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
            );
        if invalid {
            if !previous_dash {
                slug.push('-');
                previous_dash = true;
            }
        } else {
            slug.push(character);
            previous_dash = false;
        }
    }
    let slug = slug.trim_matches(['-', '.']).trim();
    let slug = if slug.is_empty() { "profile" } else { slug };
    let mut slug: String = slug.chars().take(60).collect();
    while slug.ends_with(['-', '.']) {
        slug.pop();
    }
    format!("{slug}.toml")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Button, ClickMode};

    #[test]
    fn presets_are_valid_and_distinct() {
        let mut seen = Vec::new();
        for preset in Preset::ALL {
            let settings = preset.settings();
            assert_eq!(settings.mode, ClickMode::Cursor);
            assert!(settings.readiness().is_ok());
            seen.push(preset.id());
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), Preset::ALL.len());
    }

    #[test]
    fn active_profile_round_trips_and_accepts_legacy_names() {
        let profiles = vec![
            Profile::new("Gaming", Preset::Default.settings()),
            Profile::new("Работа", Preset::Default.settings()),
        ];
        assert_eq!(
            ActiveProfile::decode("user:Gaming", &profiles),
            ActiveProfile::User("Gaming".to_string())
        );
        assert_eq!(
            ActiveProfile::decode("Работа", &profiles),
            ActiveProfile::User("Работа".to_string())
        );
        assert_eq!(
            ActiveProfile::decode("", &profiles),
            ActiveProfile::Preset(Preset::Default)
        );
        for active in [
            ActiveProfile::Preset(Preset::Default),
            ActiveProfile::User("Gaming".to_string()),
        ] {
            assert_eq!(ActiveProfile::decode(&active.encode(), &profiles), active);
        }
    }

    #[test]
    fn removed_presets_decode_to_the_default() {
        let profiles = vec![Profile::new("Gaming", Preset::Default.settings())];
        for legacy in [
            "preset:precise",
            "preset:fast",
            "preset:double",
            "precise",
            "fast",
            "double",
            "preset:unknown",
        ] {
            assert_eq!(
                ActiveProfile::decode(legacy, &profiles),
                ActiveProfile::Preset(Preset::Default),
                "{legacy}"
            );
        }
    }

    #[test]
    fn duplicate_names_get_a_suffix() {
        let profiles = vec![
            Profile::new("Gaming", Preset::Default.settings()),
            Profile::new("gaming (2)", Preset::Default.settings()),
        ];
        assert_eq!(unique_name("Gaming", &profiles), "Gaming (3)");
        assert_eq!(unique_name("Office", &profiles), "Office");
        assert_eq!(unique_name("  ", &profiles), "Profile");
        assert_eq!(
            unique_profile_name("Default", &profiles, |name| name == "Default"),
            "Default (2)"
        );
        assert_eq!(
            unique_profile_name("Gaming", &profiles, |_| false),
            "Gaming (3)"
        );
    }

    #[test]
    fn validate_and_rename_profiles_safely() {
        let mut profiles = vec![
            Profile::new("Gaming", Preset::Default.settings()),
            Profile::new("Work", Preset::Default.settings()),
        ];
        let mut active = ActiveProfile::User("Gaming".to_string());

        let reserved = |name: &str| name.eq_ignore_ascii_case("Default");
        assert_eq!(
            validate_new_name("  ", &profiles, None, reserved),
            Err(NameError::Empty)
        );
        assert_eq!(
            validate_new_name(
                &"x".repeat(MAX_PROFILE_NAME_CHARS + 1),
                &profiles,
                None,
                reserved,
            ),
            Err(NameError::TooLong)
        );
        assert_eq!(
            validate_new_name("default", &profiles, None, reserved),
            Err(NameError::Reserved)
        );
        assert_eq!(
            validate_new_name("work", &profiles, None, reserved),
            Err(NameError::Taken)
        );
        assert_eq!(
            validate_new_name("work", &profiles, Some("Work"), reserved),
            Ok("work".to_string())
        );

        // A case-only rename updates the stored name and active reference.
        assert_eq!(
            rename(&mut profiles, &mut active, "Gaming", "gaming", reserved),
            Ok("gaming".to_string())
        );
        assert_eq!(profiles[0].name, "gaming");
        assert_eq!(active, ActiveProfile::User("gaming".to_string()));

        // Renaming an inactive profile leaves the active reference alone.
        let mut active = ActiveProfile::User("gaming".to_string());
        assert_eq!(
            rename(&mut profiles, &mut active, "Work", "Office", reserved),
            Ok("Office".to_string())
        );
        assert_eq!(profiles[1].name, "Office");
        assert_eq!(active, ActiveProfile::User("gaming".to_string()));

        assert_eq!(
            rename(&mut profiles, &mut active, "Office", "GAMING", reserved),
            Err(NameError::Taken)
        );
        assert_eq!(
            rename(&mut profiles, &mut active, "Office", "Default", reserved),
            Err(NameError::Reserved)
        );
        assert_eq!(
            rename(&mut profiles, &mut active, "Missing", "Fresh", reserved),
            Err(NameError::Missing)
        );
        assert_eq!(profiles[1].name, "Office");
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("My profile"), "My-profile.toml");
        assert_eq!(file_name("a/b:c*?"), "a-b-c.toml");
        assert_eq!(file_name("..."), "profile.toml");
        assert!(file_name(&"x".repeat(120)).len() <= 65);
    }

    #[test]
    fn export_and_import_round_trip() {
        let settings = Preset::Default
            .settings()
            .with_mode(ClickMode::Point)
            .with_target(Some(crate::state::Point::new(12, 34)))
            .unwrap()
            .with_spread_px(18)
            .unwrap();
        let settings = Settings {
            button: Button::Forward,
            ..settings
        };
        let directory =
            std::env::temp_dir().join(format!("v-autoclicker-profile-test-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("My profile");
        let written = export_file(&path, "My profile", &settings).unwrap();
        assert_eq!(
            written.extension().and_then(|value| value.to_str()),
            Some("toml")
        );

        let imported = import_file(&written).unwrap();
        assert_eq!(imported.name, "My profile");
        assert!(imported.settings.equivalent(&settings));
        assert_eq!(imported.settings.button, Button::Forward);
        assert_eq!(imported.settings.spread_px, 18);

        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn import_falls_back_to_the_file_stem() {
        let directory =
            std::env::temp_dir().join(format!("v-autoclicker-profile-stem-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("Office.toml");
        let file = ProfileFile {
            format: PROFILE_FORMAT,
            name: String::new(),
            settings: PersistedClickSettings::new(&Preset::Default.settings()),
        };
        fs::write(&path, toml::to_string_pretty(&file).unwrap()).unwrap();
        assert_eq!(import_file(&path).unwrap().name, "Office");

        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn import_rejects_bad_files() {
        let directory =
            std::env::temp_dir().join(format!("v-autoclicker-profile-bad-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("bad.toml");
        fs::write(&path, "not toml at all").unwrap();
        assert!(import_file(&path).is_err());

        fs::write(
            &path,
            "format = 99\nname = \"x\"\n[settings]\ncps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n",
        )
        .unwrap();
        assert!(import_file(&path).is_err());

        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn text_paths_expand_tilde_and_add_extension() {
        let path = resolve_text_path("~/profiles/Work", "Work").unwrap();
        if let Some(home) = crate::platform::home_dir() {
            assert_eq!(path, home.join("profiles").join("Work.toml"));
        }

        let path = resolve_text_path("/tmp/office", "Office").unwrap();
        assert_eq!(path, PathBuf::from("/tmp/office.toml"));
        assert!(resolve_text_path("   ", "Office").is_err());
    }
}
