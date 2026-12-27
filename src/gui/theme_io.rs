//! Portable theme files.
//!
//! A theme document is a small TOML file with the same fields as the theme
//! editor. Background images are stored next to it as a sidecar, so a theme
//! can be moved to another machine by copying both files. Import copies the
//! image into the app's `backgrounds` folder and never trusts paths outside
//! the folder that contains the document.

use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::config::{
    self, BackgroundFit, CustomTheme, DEFAULT_THEME_BACKGROUND_COLOR, MAX_THEME_NAME_CHARS,
    MAX_THEME_TRANSPARENCY, Theme, ThemeBackground, format_hex_color, parse_hex_color,
};

pub const THEME_FORMAT: u32 = 1;
pub const MAX_IMPORT_BYTES: u64 = 1024 * 1024;
pub const MAX_BACKGROUND_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct ThemeFile {
    #[serde(default = "default_format")]
    format: u32,
    #[serde(default)]
    name: String,
    #[serde(default)]
    base: String,
    #[serde(default)]
    accent: String,
    #[serde(default)]
    glass: bool,
    #[serde(default)]
    transparency: u8,
    #[serde(default)]
    background: String,
    #[serde(default)]
    background_color: Option<String>,
    #[serde(default)]
    background_image: Option<String>,
    #[serde(default)]
    fit: String,
    #[serde(default)]
    dim: u8,
}

fn default_format() -> u32 {
    THEME_FORMAT
}

/// Writes `theme` and its sidecar image (when present) to `path`.
pub fn export_file(path: &Path, theme: &CustomTheme) -> Result<PathBuf> {
    let path = prepare_export_path(path.to_path_buf(), &theme.name);
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("{} has no parent directory", path.display()))?;
    if !parent.as_os_str().is_empty() && !parent.is_dir() {
        anyhow::bail!("folder {} does not exist", parent.display());
    }

    let (background, background_color, background_image) = match &theme.background {
        ThemeBackground::None => ("none".to_string(), None, None),
        ThemeBackground::Color(rgb) => ("color".to_string(), Some(format_hex_color(*rgb)), None),
        ThemeBackground::Image(source) => {
            if !source.is_file() {
                anyhow::bail!("background image not found: {}", source.display());
            }
            let extension = image_extension(source).ok_or_else(|| {
                anyhow::anyhow!("unsupported background image format: {}", source.display())
            })?;
            let destination = sidecar_path(&path, extension).ok_or_else(|| {
                anyhow::anyhow!("cannot place a sidecar next to {}", path.display())
            })?;
            if !same_file(source, &destination) {
                fs::copy(source, &destination).with_context(|| {
                    format!(
                        "failed to copy {} to {}",
                        source.display(),
                        destination.display()
                    )
                })?;
            }
            let destination = destination
                .strip_prefix(parent)
                .unwrap_or(&destination)
                .to_string_lossy()
                .into_owned();
            ("image".to_string(), None, Some(destination))
        }
    };

    let file = ThemeFile {
        format: THEME_FORMAT,
        name: theme.name.trim().to_string(),
        base: theme.base.as_str().to_string(),
        accent: format_hex_color(theme.accent),
        glass: theme.glass,
        transparency: theme.transparency,
        background,
        background_color,
        background_image,
        fit: theme.fit.as_str().to_string(),
        dim: theme.dim,
    };
    let text = toml::to_string_pretty(&file).context("failed to serialize the theme")?;
    fs::write(&path, text).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(path)
}

/// Imports a theme and copies its background image into the user's
/// `backgrounds` folder.
pub fn import_file(path: &Path, id: u32) -> Result<CustomTheme> {
    let backgrounds = config::backgrounds_dir()?;
    import_file_into(path, id, &backgrounds)
}

/// Same as [`import_file`], with an explicit backgrounds folder. Exposed for
/// tests so they never touch the user's configuration directory.
pub fn import_file_into(path: &Path, id: u32, backgrounds: &Path) -> Result<CustomTheme> {
    let metadata =
        fs::metadata(path).with_context(|| format!("failed to read {}", path.display()))?;
    if !metadata.is_file() {
        anyhow::bail!("{} is not a file", path.display());
    }
    if metadata.len() > MAX_IMPORT_BYTES {
        anyhow::bail!("the file is larger than 1 MiB");
    }
    let text =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let file: ThemeFile = toml::from_str(&text).context("the file is not a valid theme")?;
    if file.format != THEME_FORMAT {
        anyhow::bail!("unsupported theme format {}", file.format);
    }

    let name = if file.name.trim().is_empty() {
        path.file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("Theme")
            .to_string()
    } else {
        file.name.trim().to_string()
    };
    if name.is_empty() {
        anyhow::bail!("the theme name is empty");
    }
    if name.chars().count() > MAX_THEME_NAME_CHARS {
        anyhow::bail!("the theme name is longer than {MAX_THEME_NAME_CHARS} characters");
    }

    let base = Theme::parse(&file.base)
        .ok_or_else(|| anyhow::anyhow!("unknown base palette: {}", file.base.trim()))?;
    let accent = parse_hex_color(&file.accent)
        .ok_or_else(|| anyhow::anyhow!("invalid accent colour: {}", file.accent.trim()))?;
    if file.dim > 80 {
        anyhow::bail!("the dim value must be between 0 and 80");
    }
    if file.transparency > MAX_THEME_TRANSPARENCY {
        anyhow::bail!("the transparency value must be between 0 and {MAX_THEME_TRANSPARENCY}");
    }

    let background = match file.background.trim().to_ascii_lowercase().as_str() {
        "" | "none" => ThemeBackground::None,
        "color" => ThemeBackground::Color(
            file.background_color
                .as_deref()
                .and_then(parse_hex_color)
                .unwrap_or(DEFAULT_THEME_BACKGROUND_COLOR),
        ),
        "image" => {
            let raw = file
                .background_image
                .as_deref()
                .map(str::trim)
                .filter(|raw| !raw.is_empty())
                .ok_or_else(|| anyhow::anyhow!("the background image path is empty"))?;
            let source = resolve_background(path, raw)?;
            let metadata = fs::metadata(&source)
                .with_context(|| format!("failed to read {}", source.display()))?;
            if metadata.len() > MAX_BACKGROUND_BYTES {
                anyhow::bail!("the background image is larger than 64 MiB");
            }
            let extension = image_extension(&source).ok_or_else(|| {
                anyhow::anyhow!("unsupported background image format: {}", source.display())
            })?;
            fs::create_dir_all(backgrounds)
                .with_context(|| format!("failed to create {}", backgrounds.display()))?;
            let destination = backgrounds.join(format!("theme-{id}.{extension}"));
            if !same_file(&source, &destination) {
                fs::copy(&source, &destination).with_context(|| {
                    format!(
                        "failed to copy {} to {}",
                        source.display(),
                        destination.display()
                    )
                })?;
            }
            ThemeBackground::Image(destination)
        }
        other => anyhow::bail!("unknown background type: {other}"),
    };

    Ok(CustomTheme {
        id,
        name,
        base,
        accent,
        glass: file.glass,
        transparency: file.transparency,
        background,
        fit: BackgroundFit::parse(&file.fit),
        dim: file.dim,
    })
}

/// Resolves a path typed by the user for import. A directory or empty input is
/// rejected; an extension is added only when the path has none.
pub fn resolve_import_path(text: &str) -> Result<PathBuf> {
    let text = text.trim();
    if text.is_empty() {
        anyhow::bail!("the file path is empty");
    }
    let path = expand_path(text);
    if path.is_dir() {
        anyhow::bail!("{} is a directory", path.display());
    }
    if path.extension().is_none() {
        return Ok(path.with_extension("toml"));
    }
    Ok(path)
}

/// Resolves a path typed by the user for export. Directories receive the
/// suggested theme file name.
pub fn resolve_text_path(text: &str, name: &str) -> Result<PathBuf> {
    let text = text.trim();
    if text.is_empty() {
        anyhow::bail!("the file path is empty");
    }
    Ok(prepare_export_path(expand_path(text), name))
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

fn expand_path(text: &str) -> PathBuf {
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
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(file_name(name))
}

/// True when exporting to the already resolved `path` would replace an
/// existing theme document or its image sidecar.
pub fn would_overwrite(path: &Path, theme: &CustomTheme) -> bool {
    if path.exists() {
        return true;
    }
    if let ThemeBackground::Image(source) = &theme.background {
        if let Some(extension) = image_extension(source) {
            if let Some(sidecar) = sidecar_path(path, extension) {
                return sidecar.exists();
            }
        }
    }
    false
}

fn sidecar_path(path: &Path, extension: &str) -> Option<PathBuf> {
    let parent = path.parent()?;
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("theme");
    Some(parent.join(format!("{stem}.{extension}")))
}

fn image_extension(path: &Path) -> Option<&'static str> {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => Some("png"),
        Some("jpg") | Some("jpeg") => Some("jpg"),
        Some("webp") => Some("webp"),
        _ => None,
    }
}

/// Resolves a sidecar image relative to the theme document. Absolute paths and
/// paths escaping the document's folder are rejected, including through
/// symlinks.
fn resolve_background(document: &Path, raw: &str) -> Result<PathBuf> {
    let raw = Path::new(raw);
    if raw.is_absolute() {
        anyhow::bail!("background images must be relative to the theme file");
    }
    if raw.components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        anyhow::bail!("the background image path leaves the theme folder");
    }
    let parent = document
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let source = parent.join(raw);
    let parent = parent
        .canonicalize()
        .with_context(|| format!("failed to resolve {}", parent.display()))?;
    let source = source
        .canonicalize()
        .with_context(|| format!("failed to resolve {}", source.display()))?;
    if !source.starts_with(&parent) || !source.is_file() {
        anyhow::bail!("background image not found: {}", source.display());
    }
    Ok(source)
}

fn same_file(left: &Path, right: &Path) -> bool {
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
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
    let slug = if slug.is_empty() { "theme" } else { slug };
    let mut slug: String = slug.chars().take(60).collect();
    while slug.ends_with(['-', '.']) {
        slug.pop();
    }
    format!("{slug}.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "v-autoclicker-theme-io-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn sample_theme() -> CustomTheme {
        CustomTheme {
            id: 3,
            name: "Night".to_string(),
            base: Theme::Ocean,
            accent: [0x3a, 0x7b, 0xd5],
            glass: true,
            transparency: 20,
            background: ThemeBackground::Color([20, 30, 40]),
            fit: BackgroundFit::Contain,
            dim: 25,
        }
    }

    #[test]
    fn color_theme_round_trips() {
        let directory = temp_dir("color");
        let backgrounds = directory.join("backgrounds");
        let target = directory.join("night");
        let written = export_file(&target, &sample_theme()).unwrap();
        assert_eq!(written, directory.join("night.toml"));

        let imported = import_file_into(&written, 9, &backgrounds).unwrap();
        assert_eq!(imported.id, 9);
        assert_eq!(imported.name, "Night");
        assert_eq!(imported.base, Theme::Ocean);
        assert_eq!(imported.accent, [0x3a, 0x7b, 0xd5]);
        assert!(imported.glass);
        assert_eq!(imported.transparency, 20);
        assert_eq!(imported.background, ThemeBackground::Color([20, 30, 40]));
        assert_eq!(imported.fit, BackgroundFit::Contain);
        assert_eq!(imported.dim, 25);
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn image_is_exported_as_a_sidecar_and_imported_into_backgrounds() {
        let directory = temp_dir("image");
        let backgrounds = directory.join("backgrounds");
        let source = directory.join("source.png");
        fs::write(&source, b"png").unwrap();
        let theme = CustomTheme {
            background: ThemeBackground::Image(source),
            ..sample_theme()
        };

        let target = directory.join("photo");
        let resolved = resolve_text_path(&target.to_string_lossy(), &theme.name).unwrap();
        assert!(!would_overwrite(&resolved, &theme));
        let written = export_file(&target, &theme).unwrap();
        let sidecar = directory.join("photo.png");
        assert!(sidecar.is_file());
        assert!(would_overwrite(&resolved, &theme));
        let text = fs::read_to_string(&written).unwrap();
        assert!(text.contains("background_image = \"photo.png\""));

        let fresh = directory.join("fresh");
        let resolved_fresh = resolve_text_path(&fresh.to_string_lossy(), &theme.name).unwrap();
        fs::write(directory.join("fresh.png"), b"existing").unwrap();
        assert!(would_overwrite(&resolved_fresh, &theme));
        assert!(!would_overwrite(
            &resolve_text_path(&directory.join("plain").to_string_lossy(), &theme.name).unwrap(),
            &CustomTheme {
                background: ThemeBackground::Color([0, 0, 0]),
                ..theme.clone()
            }
        ));

        let imported = import_file_into(&written, 4, &backgrounds).unwrap();
        let ThemeBackground::Image(path) = imported.background else {
            panic!("expected an image background");
        };
        assert!(path.starts_with(&backgrounds));
        assert_eq!(fs::read(path).unwrap(), b"png");
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn import_validates_fields_and_image_paths() {
        let directory = temp_dir("validation");
        let backgrounds = directory.join("backgrounds");
        let path = directory.join("bad.toml");
        fs::write(
            &path,
            "format = 1\nname = \"Bad\"\nbase = \"missing\"\naccent = \"#112233\"\n",
        )
        .unwrap();
        assert!(import_file_into(&path, 1, &backgrounds).is_err());

        fs::write(
            &path,
            "format = 1\nname = \"Bad\"\nbase = \"ocean\"\naccent = \"nope\"\n",
        )
        .unwrap();
        assert!(import_file_into(&path, 1, &backgrounds).is_err());

        fs::write(
            &path,
            "format = 1\nname = \"Bad\"\nbase = \"ocean\"\naccent = \"#112233\"\nbackground = \"image\"\nbackground_image = \"../escape.png\"\n",
        )
        .unwrap();
        assert!(import_file_into(&path, 1, &backgrounds).is_err());

        fs::write(
            &path,
            "format = 1\nname = \"Bad\"\nbase = \"ocean\"\naccent = \"#112233\"\ndim = 81\n",
        )
        .unwrap();
        assert!(import_file_into(&path, 1, &backgrounds).is_err());

        fs::write(
            &path,
            "format = 1\nname = \"Bad\"\nbase = \"ocean\"\naccent = \"#112233\"\ntransparency = 51\n",
        )
        .unwrap();
        assert!(import_file_into(&path, 1, &backgrounds).is_err());

        fs::write(
            &path,
            "format = 1\nname = \"Bad\"\nbase = \"ocean\"\naccent = \"#112233\"\nbackground = \"image\"\nbackground_image = \"picture.gif\"\n",
        )
        .unwrap();
        fs::write(directory.join("picture.gif"), b"gif").unwrap();
        assert!(import_file_into(&path, 1, &backgrounds).is_err());
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn legacy_theme_files_without_transparency_stay_opaque() {
        let directory = temp_dir("legacy");
        let backgrounds = directory.join("backgrounds");
        let path = directory.join("legacy.toml");
        fs::write(
            &path,
            "format = 1\nname = \"Legacy\"\nbase = \"ocean\"\naccent = \"#112233\"\nglass = true\n",
        )
        .unwrap();
        let imported = import_file_into(&path, 3, &backgrounds).unwrap();
        assert!(imported.glass);
        assert_eq!(imported.transparency, 0);
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn import_path_rejects_directories_and_empty_input() {
        let directory = temp_dir("paths");
        assert!(resolve_import_path("   ").is_err());
        assert!(resolve_import_path(&directory.to_string_lossy()).is_err());
        let path = resolve_import_path(&directory.join("theme").to_string_lossy()).unwrap();
        assert_eq!(path.extension().and_then(|ext| ext.to_str()), Some("toml"));
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn file_paths_are_safe_and_get_toml_extension() {
        assert_eq!(file_name("Night Sky"), "Night-Sky.toml");
        assert_eq!(file_name("../../"), "theme.toml");
        assert_eq!(file_name(""), "theme.toml");
        let path = resolve_text_path("/tmp/night", "Night").unwrap();
        assert_eq!(path, PathBuf::from("/tmp/night.toml"));
        assert!(resolve_text_path("   ", "Night").is_err());
    }
}
