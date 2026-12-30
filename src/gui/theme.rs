use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use anyhow::{Context as _, Result};
use egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, TextStyle, Vec2,
};

use super::config::{
    BackgroundFit, CustomTheme, MAX_THEME_TRANSPARENCY, Theme, ThemeBackground, Wallpaper,
};

// Each palette keeps the same signal accent for active clicks while the
// surrounding surface changes: paper, graphite, sand, ocean, forest, contrast,
// rose, lavender, nord, glacier, mint, ember, plum or wine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Palette {
    dark: bool,
    glass: bool,
    bg: Color32,
    panel: Color32,
    input: Color32,
    line: Color32,
    line_soft: Color32,
    text: Color32,
    muted: Color32,
    dim: Color32,
    warning: Color32,
    danger: Color32,
    accent: Color32,
}

const PAPER: Palette = Palette {
    dark: false,
    glass: false,
    bg: Color32::from_rgb(243, 241, 235),
    panel: Color32::from_rgb(250, 249, 245),
    input: Color32::from_rgb(236, 233, 226),
    line: Color32::from_rgb(210, 205, 195),
    line_soft: Color32::from_rgb(227, 223, 214),
    text: Color32::from_rgb(24, 23, 20),
    muted: Color32::from_rgb(106, 102, 94),
    dim: Color32::from_rgb(143, 137, 127),
    warning: Color32::from_rgb(164, 98, 15),
    danger: Color32::from_rgb(169, 46, 34),
    accent: Color32::from_rgb(209, 73, 44),
};

const GRAPHITE: Palette = Palette {
    dark: true,
    glass: false,
    bg: Color32::from_rgb(24, 24, 22),
    panel: Color32::from_rgb(33, 33, 30),
    input: Color32::from_rgb(43, 42, 38),
    line: Color32::from_rgb(69, 67, 60),
    line_soft: Color32::from_rgb(50, 49, 44),
    text: Color32::from_rgb(238, 235, 226),
    muted: Color32::from_rgb(174, 168, 156),
    dim: Color32::from_rgb(126, 121, 112),
    warning: Color32::from_rgb(226, 166, 74),
    danger: Color32::from_rgb(234, 108, 94),
    accent: Color32::from_rgb(209, 73, 44),
};

const SAND: Palette = Palette {
    dark: false,
    glass: false,
    bg: Color32::from_rgb(243, 235, 219),
    panel: Color32::from_rgb(250, 244, 232),
    input: Color32::from_rgb(235, 225, 205),
    line: Color32::from_rgb(216, 203, 179),
    line_soft: Color32::from_rgb(231, 220, 199),
    text: Color32::from_rgb(52, 42, 28),
    muted: Color32::from_rgb(124, 109, 89),
    dim: Color32::from_rgb(157, 144, 124),
    warning: Color32::from_rgb(171, 102, 18),
    danger: Color32::from_rgb(170, 52, 37),
    accent: Color32::from_rgb(184, 86, 46),
};

const OCEAN: Palette = Palette {
    dark: true,
    glass: false,
    bg: Color32::from_rgb(17, 26, 36),
    panel: Color32::from_rgb(24, 35, 47),
    input: Color32::from_rgb(32, 46, 60),
    line: Color32::from_rgb(52, 70, 88),
    line_soft: Color32::from_rgb(37, 52, 67),
    text: Color32::from_rgb(226, 237, 245),
    muted: Color32::from_rgb(156, 177, 194),
    dim: Color32::from_rgb(110, 131, 148),
    warning: Color32::from_rgb(229, 172, 80),
    danger: Color32::from_rgb(238, 112, 104),
    accent: Color32::from_rgb(78, 178, 199),
};

const FOREST: Palette = Palette {
    dark: true,
    glass: false,
    bg: Color32::from_rgb(19, 27, 22),
    panel: Color32::from_rgb(26, 36, 30),
    input: Color32::from_rgb(35, 48, 40),
    line: Color32::from_rgb(56, 74, 62),
    line_soft: Color32::from_rgb(41, 56, 47),
    text: Color32::from_rgb(228, 238, 229),
    muted: Color32::from_rgb(159, 177, 161),
    dim: Color32::from_rgb(112, 132, 115),
    warning: Color32::from_rgb(222, 169, 79),
    danger: Color32::from_rgb(234, 112, 96),
    accent: Color32::from_rgb(112, 180, 128),
};

const CONTRAST: Palette = Palette {
    dark: false,
    glass: false,
    bg: Color32::from_rgb(255, 255, 255),
    panel: Color32::from_rgb(248, 248, 248),
    input: Color32::from_rgb(235, 235, 235),
    line: Color32::from_rgb(28, 28, 28),
    line_soft: Color32::from_rgb(160, 160, 160),
    text: Color32::from_rgb(0, 0, 0),
    muted: Color32::from_rgb(55, 55, 55),
    dim: Color32::from_rgb(90, 90, 90),
    warning: Color32::from_rgb(150, 80, 0),
    danger: Color32::from_rgb(190, 0, 0),
    accent: Color32::from_rgb(250, 204, 21),
};

const ROSE: Palette = Palette {
    dark: false,
    glass: false,
    bg: Color32::from_rgb(250, 240, 241),
    panel: Color32::from_rgb(253, 247, 247),
    input: Color32::from_rgb(245, 229, 231),
    line: Color32::from_rgb(224, 199, 203),
    line_soft: Color32::from_rgb(239, 221, 224),
    text: Color32::from_rgb(59, 35, 39),
    muted: Color32::from_rgb(140, 106, 112),
    dim: Color32::from_rgb(179, 152, 157),
    warning: Color32::from_rgb(168, 106, 18),
    danger: Color32::from_rgb(179, 58, 72),
    accent: Color32::from_rgb(194, 85, 106),
};

const LAVENDER: Palette = Palette {
    dark: false,
    glass: false,
    bg: Color32::from_rgb(243, 240, 250),
    panel: Color32::from_rgb(250, 248, 253),
    input: Color32::from_rgb(233, 228, 245),
    line: Color32::from_rgb(211, 203, 230),
    line_soft: Color32::from_rgb(228, 222, 241),
    text: Color32::from_rgb(46, 40, 66),
    muted: Color32::from_rgb(115, 107, 140),
    dim: Color32::from_rgb(162, 154, 184),
    warning: Color32::from_rgb(151, 107, 20),
    danger: Color32::from_rgb(176, 71, 90),
    accent: Color32::from_rgb(124, 107, 196),
};

const NORD: Palette = Palette {
    dark: true,
    glass: false,
    bg: Color32::from_rgb(46, 52, 64),
    panel: Color32::from_rgb(53, 60, 74),
    input: Color32::from_rgb(59, 66, 82),
    line: Color32::from_rgb(76, 86, 106),
    line_soft: Color32::from_rgb(67, 76, 94),
    text: Color32::from_rgb(236, 239, 244),
    muted: Color32::from_rgb(170, 179, 197),
    dim: Color32::from_rgb(123, 134, 156),
    warning: Color32::from_rgb(235, 203, 139),
    danger: Color32::from_rgb(191, 97, 106),
    accent: Color32::from_rgb(136, 192, 208),
};

const GLACIER: Palette = Palette {
    dark: false,
    glass: false,
    bg: Color32::from_rgb(239, 244, 248),
    panel: Color32::from_rgb(248, 251, 253),
    input: Color32::from_rgb(228, 236, 243),
    line: Color32::from_rgb(196, 209, 221),
    line_soft: Color32::from_rgb(216, 226, 235),
    text: Color32::from_rgb(20, 32, 43),
    muted: Color32::from_rgb(78, 96, 111),
    dim: Color32::from_rgb(128, 145, 160),
    warning: Color32::from_rgb(150, 92, 12),
    danger: Color32::from_rgb(176, 52, 52),
    accent: Color32::from_rgb(56, 127, 168),
};

const MINT: Palette = Palette {
    dark: false,
    glass: false,
    bg: Color32::from_rgb(238, 244, 238),
    panel: Color32::from_rgb(247, 251, 247),
    input: Color32::from_rgb(226, 236, 227),
    line: Color32::from_rgb(195, 214, 198),
    line_soft: Color32::from_rgb(218, 231, 220),
    text: Color32::from_rgb(22, 36, 26),
    muted: Color32::from_rgb(81, 104, 84),
    dim: Color32::from_rgb(134, 156, 137),
    warning: Color32::from_rgb(146, 95, 15),
    danger: Color32::from_rgb(170, 56, 56),
    accent: Color32::from_rgb(62, 138, 99),
};

const EMBER: Palette = Palette {
    dark: true,
    glass: false,
    bg: Color32::from_rgb(30, 25, 22),
    panel: Color32::from_rgb(38, 32, 28),
    input: Color32::from_rgb(47, 40, 35),
    line: Color32::from_rgb(69, 58, 50),
    line_soft: Color32::from_rgb(52, 44, 38),
    text: Color32::from_rgb(242, 234, 228),
    muted: Color32::from_rgb(184, 169, 158),
    dim: Color32::from_rgb(138, 122, 110),
    warning: Color32::from_rgb(226, 176, 114),
    danger: Color32::from_rgb(209, 107, 96),
    accent: Color32::from_rgb(224, 139, 74),
};

const PLUM: Palette = Palette {
    dark: true,
    glass: false,
    bg: Color32::from_rgb(32, 26, 38),
    panel: Color32::from_rgb(41, 33, 48),
    input: Color32::from_rgb(50, 40, 59),
    line: Color32::from_rgb(70, 58, 81),
    line_soft: Color32::from_rgb(54, 44, 63),
    text: Color32::from_rgb(239, 232, 245),
    muted: Color32::from_rgb(185, 169, 198),
    dim: Color32::from_rgb(139, 122, 153),
    warning: Color32::from_rgb(217, 176, 111),
    danger: Color32::from_rgb(212, 117, 138),
    accent: Color32::from_rgb(176, 127, 208),
};

const WINE: Palette = Palette {
    dark: true,
    glass: false,
    bg: Color32::from_rgb(33, 22, 26),
    panel: Color32::from_rgb(43, 29, 34),
    input: Color32::from_rgb(52, 36, 42),
    line: Color32::from_rgb(73, 52, 59),
    line_soft: Color32::from_rgb(56, 39, 45),
    text: Color32::from_rgb(243, 232, 235),
    muted: Color32::from_rgb(190, 167, 173),
    dim: Color32::from_rgb(143, 118, 125),
    warning: Color32::from_rgb(222, 172, 102),
    danger: Color32::from_rgb(214, 100, 96),
    accent: Color32::from_rgb(184, 90, 108),
};

// A simulated frosted-glass theme. The backdrop is drawn by
// [`paint_backdrop`] and the cards float above it as translucent panes; no OS
// blur is involved, so it renders identically through the software backend.
const LIQUID_GLASS: Palette = Palette {
    dark: false,
    glass: true,
    bg: Color32::from_rgb(231, 234, 239),
    panel: Color32::from_rgb(250, 252, 255),
    input: Color32::from_rgb(255, 255, 255),
    // Lines are only a fallback: the glass theme derives its own dark
    // hairlines and light rims in [`line`], [`line_soft`] and [`card`].
    line: Color32::from_rgb(255, 255, 255),
    line_soft: Color32::from_rgb(255, 255, 255),
    text: Color32::from_rgb(29, 29, 31),
    muted: Color32::from_rgb(72, 72, 74),
    dim: Color32::from_rgb(110, 110, 115),
    warning: Color32::from_rgb(178, 80, 0),
    danger: Color32::from_rgb(215, 0, 21),
    accent: Color32::from_rgb(10, 132, 255),
};

/// Corner radii shared by the card frame, its specular edge and the dialog
/// pane so the painted rim can never drift away from the rounded fill.
const GLASS_CARD_RADIUS: u8 = 18;
const GLASS_DIALOG_RADIUS: u8 = 22;
const CARD_RADIUS: u8 = 16;
const DIALOG_RADIUS: u8 = 20;

const SANS_REGULAR: &str = "plex-sans-regular";
const SANS_MEDIUM: &str = "plex-sans-medium";
const SANS_SEMIBOLD: &str = "plex-sans-semibold";
const MONO_REGULAR: &str = "plex-mono-regular";
const MONO_MEDIUM: &str = "plex-mono-medium";

const FAMILY_SANS_MEDIUM: &str = "plex-sans-medium-family";
const FAMILY_SANS_SEMIBOLD: &str = "plex-sans-semibold-family";
const FAMILY_MONO_MEDIUM: &str = "plex-mono-medium-family";

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static REDUCE_MOTION: AtomicBool = AtomicBool::new(false);
static HIGH_CONTRAST: AtomicBool = AtomicBool::new(false);
static GLASS_OPACITY: AtomicU8 = AtomicU8::new(55);
static GLASS_TRANSPARENCY: AtomicU8 = AtomicU8::new(0);
static CUSTOM: Mutex<Option<RuntimeTheme>> = Mutex::new(None);
static DECORATED: AtomicBool = AtomicBool::new(false);
/// Incremented whenever the effective backdrop (custom image/tint or built-in
/// wallpaper) changes. Painters keep a thread-local copy and only touch the
/// custom-theme mutex when this generation moves.
static BACKDROP_GEN: AtomicU64 = AtomicU64::new(1);

/// Palette colours are read on almost every widget draw. They are kept as
/// plain atomics instead of behind the custom-theme mutex so the hot path
/// never locks.
const fn pack_color(color: Color32) -> u32 {
    (color.r() as u32)
        | ((color.g() as u32) << 8)
        | ((color.b() as u32) << 16)
        | ((color.a() as u32) << 24)
}

const fn unpack_color(bits: u32) -> Color32 {
    Color32::from_rgba_premultiplied(
        (bits & 0xff) as u8,
        ((bits >> 8) & 0xff) as u8,
        ((bits >> 16) & 0xff) as u8,
        ((bits >> 24) & 0xff) as u8,
    )
}

struct CachedColor(AtomicU32);

impl CachedColor {
    const fn new(color: Color32) -> Self {
        Self(AtomicU32::new(pack_color(color)))
    }

    #[inline]
    fn get(&self) -> Color32 {
        unpack_color(self.0.load(Ordering::Relaxed))
    }

    #[inline]
    fn set(&self, color: Color32) {
        self.0.store(pack_color(color), Ordering::Relaxed);
    }
}

struct EffectivePalette {
    dark: AtomicBool,
    glass: AtomicBool,
    bg: CachedColor,
    panel: CachedColor,
    input: CachedColor,
    line: CachedColor,
    line_soft: CachedColor,
    text: CachedColor,
    muted: CachedColor,
    dim: CachedColor,
    warning: CachedColor,
    danger: CachedColor,
    accent: CachedColor,
}

static EFFECTIVE: EffectivePalette = EffectivePalette {
    dark: AtomicBool::new(PAPER.dark),
    glass: AtomicBool::new(PAPER.glass),
    bg: CachedColor::new(PAPER.bg),
    panel: CachedColor::new(PAPER.panel),
    input: CachedColor::new(PAPER.input),
    line: CachedColor::new(PAPER.line),
    line_soft: CachedColor::new(PAPER.line_soft),
    text: CachedColor::new(PAPER.text),
    muted: CachedColor::new(PAPER.muted),
    dim: CachedColor::new(PAPER.dim),
    warning: CachedColor::new(PAPER.warning),
    danger: CachedColor::new(PAPER.danger),
    accent: CachedColor::new(PAPER.accent),
};

impl EffectivePalette {
    fn load(&self) -> Palette {
        Palette {
            dark: self.dark.load(Ordering::Relaxed),
            glass: self.glass.load(Ordering::Relaxed),
            bg: self.bg.get(),
            panel: self.panel.get(),
            input: self.input.get(),
            line: self.line.get(),
            line_soft: self.line_soft.get(),
            text: self.text.get(),
            muted: self.muted.get(),
            dim: self.dim.get(),
            warning: self.warning.get(),
            danger: self.danger.get(),
            accent: self.accent.get(),
        }
    }

    fn store(&self, palette: Palette) {
        self.dark.store(palette.dark, Ordering::Relaxed);
        self.glass.store(palette.glass, Ordering::Relaxed);
        self.bg.set(palette.bg);
        self.panel.set(palette.panel);
        self.input.set(palette.input);
        self.line.set(palette.line);
        self.line_soft.set(palette.line_soft);
        self.text.set(palette.text);
        self.muted.set(palette.muted);
        self.dim.set(palette.dim);
        self.warning.set(palette.warning);
        self.danger.set(palette.danger);
        self.accent.set(palette.accent);
    }
}

/// Refreshes the lock-free palette and backdrop flags from the currently
/// installed built-in or custom theme. Called only when theme state changes.
fn publish_theme_state() {
    let (base, decorated, transparency) = match CUSTOM.lock() {
        Ok(custom) => match custom.as_ref() {
            Some(runtime) => {
                let decorated = runtime.image.is_some()
                    || runtime.tint.is_some()
                    || runtime.wallpaper != Wallpaper::None;
                (runtime.palette, decorated, runtime.transparency)
            }
            None => {
                let theme = current_theme();
                (
                    palette_for(theme),
                    theme.wallpaper() != Wallpaper::None,
                    default_transparency(theme),
                )
            }
        },
        Err(_) => {
            let theme = current_theme();
            (
                palette_for(theme),
                theme.wallpaper() != Wallpaper::None,
                default_transparency(theme),
            )
        }
    };
    let contrast = high_contrast_active();
    EFFECTIVE.store(high_contrast_palette(base, contrast));
    DECORATED.store(decorated && !contrast, Ordering::Relaxed);
    GLASS_TRANSPARENCY.store(
        if contrast {
            0
        } else {
            transparency.min(MAX_THEME_TRANSPARENCY)
        },
        Ordering::Relaxed,
    );
    BACKDROP_GEN.fetch_add(1, Ordering::Release);
}

/// Default extra glass transparency for a built-in palette. Custom themes
/// carry their own value; only Liquid Glass starts with a slight effect.
pub fn default_transparency(theme: Theme) -> u8 {
    if theme == Theme::LiquidGlass { 15 } else { 0 }
}

/// Effective transparency of the active theme, in percent.
pub fn transparency() -> u8 {
    GLASS_TRANSPARENCY.load(Ordering::Relaxed)
}

const HIGH_CONTRAST_LIGHT: Palette = Palette {
    dark: false,
    glass: false,
    bg: Color32::from_rgb(255, 255, 255),
    panel: Color32::from_rgb(255, 255, 255),
    input: Color32::from_rgb(238, 238, 238),
    line: Color32::from_rgb(0, 0, 0),
    line_soft: Color32::from_rgb(96, 96, 96),
    text: Color32::from_rgb(0, 0, 0),
    muted: Color32::from_rgb(28, 28, 28),
    dim: Color32::from_rgb(52, 52, 52),
    warning: Color32::from_rgb(122, 62, 0),
    danger: Color32::from_rgb(160, 0, 0),
    accent: Color32::from_rgb(0, 90, 156),
};

const HIGH_CONTRAST_DARK: Palette = Palette {
    dark: true,
    glass: false,
    bg: Color32::from_rgb(0, 0, 0),
    panel: Color32::from_rgb(18, 18, 18),
    input: Color32::from_rgb(36, 36, 36),
    line: Color32::from_rgb(255, 255, 255),
    line_soft: Color32::from_rgb(160, 160, 160),
    text: Color32::from_rgb(255, 255, 255),
    muted: Color32::from_rgb(224, 224, 224),
    dim: Color32::from_rgb(184, 184, 184),
    warning: Color32::from_rgb(255, 209, 102),
    danger: Color32::from_rgb(255, 107, 107),
    accent: Color32::from_rgb(102, 217, 255),
};

fn high_contrast_active() -> bool {
    HIGH_CONTRAST.load(Ordering::Relaxed)
}

fn high_contrast_palette(palette: Palette, enabled: bool) -> Palette {
    if !enabled {
        return palette;
    }
    if palette.dark {
        HIGH_CONTRAST_DARK
    } else {
        HIGH_CONTRAST_LIGHT
    }
}

fn suppress_decorations(runtime: &mut RuntimeTheme, enabled: bool) {
    if enabled {
        runtime.image = None;
        runtime.tint = None;
        runtime.wallpaper = Wallpaper::None;
    }
}

struct RuntimeTheme {
    palette: Palette,
    wallpaper: Wallpaper,
    tint: Option<Color32>,
    image: Option<BackgroundImage>,
    transparency: u8,
}

#[derive(Clone)]
struct BackgroundImage {
    texture: egui::TextureHandle,
    size: Vec2,
    fit: BackgroundFit,
    dim: u8,
}

impl RuntimeTheme {
    fn resolve(custom: &CustomTheme) -> Self {
        let mut palette = palette_for(custom.base);
        palette.accent = Color32::from_rgb(custom.accent[0], custom.accent[1], custom.accent[2]);
        palette.glass = custom.glass || custom.base == Theme::LiquidGlass;
        let (wallpaper, tint) = match &custom.background {
            ThemeBackground::Color(rgb) => (
                Wallpaper::None,
                Some(Color32::from_rgb(rgb[0], rgb[1], rgb[2])),
            ),
            ThemeBackground::Image(_) => (Wallpaper::None, None),
            ThemeBackground::None if palette.glass => (Wallpaper::Glass, None),
            ThemeBackground::None => (Wallpaper::None, None),
        };
        Self {
            palette,
            wallpaper,
            tint,
            image: None,
            transparency: custom.transparency.min(MAX_THEME_TRANSPARENCY),
        }
    }
}

/// Downscales an RGBA image so its longest side fits within `max_side`.
fn resize_rgba(rgba: image::RgbaImage, max_side: u32) -> (u32, u32, image::RgbaImage) {
    let (width, height) = rgba.dimensions();
    if width.max(height) <= max_side {
        return (width, height, rgba);
    }
    let scale = max_side as f32 / width.max(height) as f32;
    let new_width = ((width as f32 * scale).round() as u32).max(1);
    let new_height = ((height as f32 * scale).round() as u32).max(1);
    let resized = image::imageops::resize(
        &rgba,
        new_width,
        new_height,
        image::imageops::FilterType::Triangle,
    );
    (new_width, new_height, resized)
}

const BACKGROUND_CACHE_ID: &str = "v-autoclicker-background-cache";

#[derive(Clone)]
struct BackgroundCache {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
    texture: Option<egui::TextureHandle>,
    size: Vec2,
}

/// Loads the custom background into a GPU texture. Images larger than 2560 px
/// on their longest side are downscaled so a 4K wallpaper cannot stall the UI
/// or exhaust memory. The decoded texture is cached per context so reopening
/// the gallery or toggling high contrast does not decode the file again.
fn load_background(
    ctx: &egui::Context,
    path: &Path,
    fit: BackgroundFit,
    dim: u8,
) -> Result<BackgroundImage> {
    let metadata = std::fs::metadata(path)
        .with_context(|| format!("could not open background {}", path.display()))?;
    let len = metadata.len();
    let modified = metadata.modified().ok();
    let cached =
        ctx.data(|data| data.get_temp::<BackgroundCache>(egui::Id::new(BACKGROUND_CACHE_ID)));
    if let Some(cache) = cached {
        if cache.path == path && cache.len == len && cache.modified == modified {
            if let Some(texture) = cache.texture {
                return Ok(BackgroundImage {
                    texture,
                    size: cache.size,
                    fit,
                    dim: dim.min(80),
                });
            }
        }
    }

    let image = image::open(path)
        .with_context(|| format!("could not open background {}", path.display()))?;
    let (width, height, rgba) = resize_rgba(image.to_rgba8(), 2560);

    let color =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], rgba.as_raw());
    let texture = ctx.load_texture(
        format!("background:{}", path.display()),
        color,
        egui::TextureOptions::LINEAR,
    );
    let size = Vec2::new(width as f32, height as f32);
    let cache = BackgroundCache {
        path: path.to_path_buf(),
        len,
        modified,
        texture: Some(texture.clone()),
        size,
    };
    ctx.data_mut(|data| data.insert_temp(egui::Id::new(BACKGROUND_CACHE_ID), cache));
    Ok(BackgroundImage {
        texture,
        size,
        fit,
        dim: dim.min(80),
    })
}

fn apply_theme(ctx: &egui::Context, theme: Theme) {
    if let Ok(mut custom) = CUSTOM.lock() {
        *custom = None;
    }
    CURRENT.store(theme.index(), Ordering::Relaxed);
    publish_theme_state();
    install_style(ctx);
    ctx.set_theme(theme_preference(theme));
}

/// Snapshot of the parts of theme state that affect painting. Used to avoid
/// requesting an extra frame when the visual result did not change.
type VisualKey = (
    Palette,
    bool,
    u8,
    Option<(egui::TextureId, BackgroundFit, u8)>,
    Option<Color32>,
    Wallpaper,
);

fn visual_key() -> VisualKey {
    let palette = palette();
    if high_contrast_active() {
        // High contrast suppresses every backdrop, so built-in wallpapers and
        // custom images must not count as visual changes while it is active.
        return (palette, false, 0, None, None, Wallpaper::None);
    }
    let custom = CUSTOM.lock().ok();
    let (image, tint, wallpaper) = custom
        .as_ref()
        .and_then(|slot| slot.as_ref())
        .map(|runtime| {
            (
                runtime
                    .image
                    .as_ref()
                    .map(|image| (image.texture.id(), image.fit, image.dim)),
                runtime.tint,
                runtime.wallpaper,
            )
        })
        .unwrap_or((None, None, current_theme().wallpaper()));
    (palette, decorated(), transparency(), image, tint, wallpaper)
}

pub fn install(ctx: &egui::Context, theme: Theme) {
    install_fonts(ctx);
    apply_theme(ctx, theme);
}

pub fn set_theme(ctx: &egui::Context, theme: Theme) {
    let before = visual_key();
    apply_theme(ctx, theme);
    if visual_key() != before {
        ctx.request_repaint();
    }
}

/// Applies a user-created theme. Returns a readable warning when the chosen
/// background image is missing, so the UI can explain the fallback instead of
/// silently showing the wrong backdrop.
pub fn install_custom(ctx: &egui::Context, custom: &CustomTheme) -> Option<String> {
    install_fonts(ctx);
    let mut runtime = RuntimeTheme::resolve(custom);
    let mut warning = None;
    suppress_decorations(&mut runtime, high_contrast_active());
    if !high_contrast_active() {
        if let ThemeBackground::Image(path) = &custom.background {
            match load_background(ctx, path, custom.fit, custom.dim) {
                Ok(image) => runtime.image = Some(image),
                Err(error) => warning = Some(format!("{error:#}")),
            }
        }
    }
    let dark = runtime.palette.dark;
    let before = visual_key();
    if let Ok(mut slot) = CUSTOM.lock() {
        *slot = Some(runtime);
    }
    CURRENT.store(custom.base.index(), Ordering::Relaxed);
    publish_theme_state();
    install_style(ctx);
    ctx.set_theme(if dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    if visual_key() != before {
        ctx.request_repaint();
    }
    warning
}

/// Applies either a built-in or a custom theme. A custom choice that no longer
/// exists falls back to Paper instead of leaving the UI unstyled.
pub fn install_choice(
    ctx: &egui::Context,
    choice: super::config::ThemeChoice,
    themes: &[CustomTheme],
) -> Option<String> {
    match choice {
        super::config::ThemeChoice::Builtin(theme) => {
            install(ctx, theme);
            None
        }
        super::config::ThemeChoice::Custom(id) => match themes.iter().find(|t| t.id == id) {
            Some(theme) => install_custom(ctx, theme),
            None => {
                install(ctx, Theme::Paper);
                Some("The selected custom theme no longer exists. Using Paper.".to_string())
            }
        },
    }
}

/// Enables the solid high-contrast palette over the selected theme. Callers
/// reinstall the current theme afterwards so the style and palette refresh.
pub fn set_high_contrast(enabled: bool) {
    let previous = HIGH_CONTRAST.swap(enabled, Ordering::Relaxed);
    if previous != enabled {
        publish_theme_state();
    }
}

/// Turns hover and transition animations on or off.
pub fn set_reduce_motion(ctx: &egui::Context, reduce: bool) {
    if REDUCE_MOTION.swap(reduce, Ordering::Relaxed) != reduce {
        install_style(ctx);
        ctx.request_repaint();
    }
}

pub fn motion_time(default: f32) -> f32 {
    if REDUCE_MOTION.load(Ordering::Relaxed) {
        0.0
    } else {
        default
    }
}

/// Glass opacity in percent, shared by Liquid Glass and custom glass themes.
pub fn set_glass_opacity(ctx: &egui::Context, value: u8) {
    let value = value.clamp(10, 100);
    if GLASS_OPACITY.swap(value, Ordering::Relaxed) != value {
        install_style(ctx);
        ctx.request_repaint();
    }
}

fn glass_alpha(base: f32, scale: f32) -> u8 {
    let opacity = GLASS_OPACITY.load(Ordering::Relaxed) as f32;
    let transparency = GLASS_TRANSPARENCY.load(Ordering::Relaxed) as f32;
    let alpha = (base + scale * opacity) * (100.0 - transparency) / 100.0;
    alpha.round().clamp(0.0, 255.0) as u8
}

const GLASS_DARK: Color32 = Color32::from_rgb(34, 36, 42);

/// Base tone for translucent glass layers: white on light glass, deep
/// charcoal on glass built over a dark palette.
fn glass_base() -> Color32 {
    if is_dark() {
        GLASS_DARK
    } else {
        Color32::WHITE
    }
}

/// Translucent pane colour whose opacity follows the glass slider.
pub fn glass_surface(base: f32, scale: f32) -> Color32 {
    alpha(glass_base(), glass_alpha(base, scale))
}

/// Glass pane colour blended towards an accent, used by controls that mix the
/// glass base with the accent on hover or selection.
pub fn glass_tinted(base: f32, scale: f32, accent: Color32, mix_t: f32) -> Color32 {
    alpha(mix(glass_base(), accent, mix_t), glass_alpha(base, scale))
}

fn glass_border() -> Color32 {
    if is_dark() {
        alpha(Color32::WHITE, 48)
    } else {
        alpha(Color32::WHITE, 220)
    }
}

fn theme_preference(theme: Theme) -> egui::ThemePreference {
    if palette_for(theme).dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    }
}

fn palette_for(theme: Theme) -> Palette {
    match theme {
        Theme::Paper => PAPER,
        Theme::Graphite => GRAPHITE,
        Theme::Sand => SAND,
        Theme::Ocean => OCEAN,
        Theme::Forest => FOREST,
        Theme::Contrast => CONTRAST,
        Theme::Rose => ROSE,
        Theme::Lavender => LAVENDER,
        Theme::Nord => NORD,
        Theme::Glacier => GLACIER,
        Theme::Mint => MINT,
        Theme::Ember => EMBER,
        Theme::Plum => PLUM,
        Theme::Wine => WINE,
        Theme::LiquidGlass => LIQUID_GLASS,
    }
}

fn palette() -> Palette {
    EFFECTIVE.load()
}

pub fn panel() -> Color32 {
    EFFECTIVE.panel.get()
}

pub fn input() -> Color32 {
    if glass() {
        glass_surface(70.0, 1.15)
    } else {
        EFFECTIVE.input.get()
    }
}

/// Slightly denser fill for editable fields and popup surfaces, where text
/// needs a calmer base than the surrounding card glass.
pub fn field() -> Color32 {
    if glass() {
        glass_surface(95.0, 1.3)
    } else {
        EFFECTIVE.input.get()
    }
}

pub fn line() -> Color32 {
    if glass() {
        // A dark hairline reads on pale glass; on dark glass the hairline has
        // to flip to white or it vanishes into the charcoal pane.
        if is_dark() {
            alpha(Color32::WHITE, 36)
        } else {
            alpha(Color32::BLACK, 30)
        }
    } else {
        EFFECTIVE.line.get()
    }
}

pub fn line_soft() -> Color32 {
    if glass() {
        if is_dark() {
            alpha(Color32::WHITE, 24)
        } else {
            alpha(Color32::BLACK, 20)
        }
    } else {
        EFFECTIVE.line_soft.get()
    }
}

pub fn glass() -> bool {
    EFFECTIVE.glass.load(Ordering::Relaxed)
}

pub fn is_dark() -> bool {
    EFFECTIVE.dark.load(Ordering::Relaxed)
}

/// A low-contrast inset used for stat strips and other grouped information.
pub fn inset() -> Color32 {
    if glass() {
        if is_dark() {
            alpha(Color32::BLACK, glass_alpha(40.0, 0.7))
        } else {
            glass_surface(50.0, 0.7)
        }
    } else if is_dark() {
        alpha(Color32::WHITE, 12)
    } else {
        alpha(Color32::BLACK, 8)
    }
}

/// Colours for the small preview swatch in the theme picker.
#[derive(Clone, Copy)]
pub struct Preview {
    pub bg: Color32,
    pub panel: Color32,
    pub text: Color32,
    pub accent: Color32,
    pub dark: bool,
    pub glass: bool,
}

pub fn preview(theme: Theme) -> Preview {
    let palette = palette_for(theme);
    Preview {
        bg: palette.bg,
        panel: palette.panel,
        text: palette.text,
        accent: palette.accent,
        dark: palette.dark,
        glass: palette.glass,
    }
}

/// Preview colours for a custom theme. Image backgrounds are represented by
/// the base surface colour; the gallery adds a real thumbnail when it can.
pub fn preview_custom(theme: &CustomTheme) -> Preview {
    let runtime = RuntimeTheme::resolve(theme);
    Preview {
        bg: runtime.tint.unwrap_or(runtime.palette.bg),
        panel: runtime.palette.panel,
        text: runtime.palette.text,
        accent: runtime.palette.accent,
        dark: runtime.palette.dark,
        glass: runtime.palette.glass,
    }
}

pub fn custom_background_image(theme: &CustomTheme) -> Option<&Path> {
    match &theme.background {
        ThemeBackground::Image(path) => Some(path),
        _ => None,
    }
}
pub struct Thumbnail {
    pub texture: egui::TextureHandle,
    pub size: Vec2,
}

/// Small preview texture for a background image. The gallery keeps these
/// handles alive, so the file is decoded once per theme instead of every
/// frame.
pub fn load_thumbnail(ctx: &egui::Context, path: &Path) -> Result<Thumbnail> {
    let image = image::open(path)
        .with_context(|| format!("could not open background {}", path.display()))?;
    let (width, height, rgba) = resize_rgba(image.to_rgba8(), 160);
    let color =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], rgba.as_raw());
    let texture = ctx.load_texture(
        format!("thumbnail:{}", path.display()),
        color,
        egui::TextureOptions::LINEAR,
    );
    Ok(Thumbnail {
        texture,
        size: Vec2::new(width as f32, height as f32),
    })
}

fn current_theme() -> Theme {
    Theme::from_index(CURRENT.load(Ordering::Relaxed))
}

fn decorated() -> bool {
    DECORATED.load(Ordering::Relaxed)
}

pub fn text() -> Color32 {
    EFFECTIVE.text.get()
}

pub fn muted() -> Color32 {
    EFFECTIVE.muted.get()
}

pub fn dim() -> Color32 {
    EFFECTIVE.dim.get()
}

pub fn accent() -> Color32 {
    EFFECTIVE.accent.get()
}

/// Darker accent variant for small blue text on pale glass. The bright system
/// blue stays reserved for fills, glyphs and focus rings.
pub fn accent_ink() -> Color32 {
    if glass() && is_dark() {
        mix(accent(), Color32::WHITE, 0.35)
    } else if glass() {
        Color32::from_rgb(0, 102, 204)
    } else {
        accent()
    }
}

/// Readable foreground for content drawn on top of an arbitrary colour.
pub fn on_color(color: Color32) -> Color32 {
    let luma = 0.299 * color.r() as f32 + 0.587 * color.g() as f32 + 0.114 * color.b() as f32;
    if luma > 150.0 {
        Color32::from_rgb(24, 23, 20)
    } else {
        Color32::from_rgb(252, 250, 245)
    }
}

/// Readable foreground for content drawn on top of [`accent`].
pub fn on_accent() -> Color32 {
    on_color(accent())
}

pub fn warning() -> Color32 {
    EFFECTIVE.warning.get()
}

pub fn danger() -> Color32 {
    EFFECTIVE.danger.get()
}

/// Fill for the in-app title bar. Glass themes keep a translucent surface so
/// the backdrop remains visible through the chrome.
pub fn titlebar_fill() -> Color32 {
    if glass() {
        glass_surface(70.0, 1.35)
    } else {
        panel()
    }
}

/// Fill for the root central panel. In the glass theme it stays transparent
/// so [`paint_backdrop`] shows through; other themes keep the flat background.
pub fn backdrop_fill() -> Color32 {
    if decorated() {
        Color32::TRANSPARENT
    } else {
        EFFECTIVE.bg.get()
    }
}

pub fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn sans_medium(size: f32) -> FontId {
    FontId::new(size, named_family(FAMILY_SANS_MEDIUM))
}

pub fn sans_semibold(size: f32) -> FontId {
    FontId::new(size, named_family(FAMILY_SANS_SEMIBOLD))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn mono_medium(size: f32) -> FontId {
    FontId::new(size, named_family(FAMILY_MONO_MEDIUM))
}

pub fn alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
    from.lerp_to_gamma(to, t.clamp(0.0, 1.0))
}

pub fn shadow() -> Shadow {
    shadow_for(is_dark())
}

pub fn rule(ui: &mut egui::Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0_f32, line_soft()),
    );
}

/// A soft rounded surface used to group related controls.
pub fn card() -> egui::Frame {
    if glass() {
        // The translucent pane is milkier than a plain white wash, and a soft
        // drop shadow separates it from the backdrop. The footer is its own
        // slim panel (not a card), so the shadow has room to breathe.
        return egui::Frame::new()
            .fill(glass_surface(65.0, 1.4))
            .stroke(Stroke::new(1.0_f32, glass_border()))
            .corner_radius(CornerRadius::same(GLASS_CARD_RADIUS))
            .inner_margin(Margin::symmetric(15, 11))
            .shadow(Shadow {
                offset: [0, 4],
                blur: 16,
                spread: 0,
                color: Color32::from_black_alpha(if is_dark() { 64 } else { 22 }),
            });
    }

    egui::Frame::new()
        .fill(panel())
        .stroke(Stroke::new(1.0_f32, line_soft()))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(Margin::symmetric(15, 11))
        .shadow(Shadow {
            offset: [0, 2],
            blur: 10,
            spread: 0,
            color: Color32::from_black_alpha(if is_dark() { 44 } else { 16 }),
        })
}

/// Draw a card and add the thin specular edge that makes the glass read as a
/// physical pane. Other themes fall back to [`card`] unchanged.
pub fn card_show<R>(
    ui: &mut egui::Ui,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    // Cards are always left-aligned inside their frame. The panel that hosts
    // them is vertically centred, and letting that layout leak into a card
    // would centre short standalone labels such as section headings.
    let response = card().show(ui, |ui| {
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), add)
            .inner
    });
    if glass() {
        paint_glass_edge(ui.painter(), response.response.rect, GLASS_CARD_RADIUS);
    }
    response
}

/// Tighter card used by the dense two-column unified workbench. It keeps the
/// same surface treatment and radius while reclaiming padding between panes.
pub fn card_show_compact<R>(
    ui: &mut egui::Ui,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let response = card()
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), add)
                .inner
        });
    if glass() {
        paint_glass_edge(ui.painter(), response.response.rect, GLASS_CARD_RADIUS);
    }
    response
}

/// Paints the light rim, top specular line and inner bottom shade of a glass
/// pane. Shared by cards and dialogs so both use the same material.
pub fn paint_glass_edge(painter: &egui::Painter, rect: egui::Rect, radius: u8) {
    let radius = CornerRadius::same(radius);
    let painter = painter.with_clip_rect(rect);
    // Dark glass uses quieter highlights and a stronger lower shade so the
    // rim does not turn into a neon outline around the charcoal pane.
    let dark = is_dark();
    let (rim, specular, sheen, shade) = if dark {
        (84, 132, 46, 96)
    } else {
        (225, 248, 90, 30)
    };
    painter.rect_stroke(
        rect.shrink(0.6),
        radius,
        Stroke::new(1.0_f32, alpha(Color32::WHITE, rim)),
        egui::StrokeKind::Inside,
    );

    let inset = radius.nw as f32;
    // A crisp specular line with a softer one just below it reads as the
    // curved edge of a glossy pane rather than a flat border.
    painter.line_segment(
        [
            egui::pos2(rect.left() + inset, rect.top() + 1.4),
            egui::pos2(rect.right() - inset, rect.top() + 1.4),
        ],
        Stroke::new(1.4_f32, alpha(Color32::WHITE, specular)),
    );
    painter.line_segment(
        [
            egui::pos2(rect.left() + inset, rect.top() + 3.4),
            egui::pos2(rect.right() - inset, rect.top() + 3.4),
        ],
        Stroke::new(1.0_f32, alpha(Color32::WHITE, sheen)),
    );
    painter.line_segment(
        [
            egui::pos2(rect.left() + inset, rect.bottom() - 1.3),
            egui::pos2(rect.right() - inset, rect.bottom() - 1.3),
        ],
        Stroke::new(1.0_f32, alpha(Color32::BLACK, shade)),
    );
}

/// Scrim painted behind modal dialogs. Glass themes keep a slightly deeper
/// dim so the frosted pane stays clearly above the blurred-looking backdrop.
pub fn modal_backdrop() -> Color32 {
    Color32::from_black_alpha(if glass() {
        if is_dark() { 150 } else { 120 }
    } else {
        140
    })
}

/// Frame for modal dialogs. Glass gets a denser frosted pane than a card so
/// it stays readable over the dimmed backdrop.
pub fn dialog() -> egui::Frame {
    if glass() {
        return egui::Frame::new()
            .fill(glass_surface(160.0, 0.8))
            // The specular rim is painted once by [`paint_dialog_edge`].
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(GLASS_DIALOG_RADIUS))
            .inner_margin(Margin::same(24))
            .shadow(Shadow {
                offset: [0, 18],
                blur: 48,
                spread: 0,
                color: Color32::from_black_alpha(if is_dark() { 110 } else { 52 }),
            });
    }

    egui::Frame::new()
        .fill(panel())
        .stroke(Stroke::new(1.0_f32, line()))
        .corner_radius(CornerRadius::same(DIALOG_RADIUS))
        .inner_margin(Margin::same(24))
        .shadow(shadow())
}

/// Adds the dialog rim after a modal has been shown, on the modal's own layer.
pub fn paint_dialog_edge(ctx: &egui::Context, layer: egui::LayerId, rect: egui::Rect) {
    if glass() {
        paint_glass_edge(&ctx.layer_painter(layer), rect, GLASS_DIALOG_RADIUS);
    }
}

/// Paints the simulated glass wallpaper. Themes without a wallpaper keep
/// their flat fill, so this is a no-op for them.
pub fn paint_backdrop(ui: &egui::Ui) {
    if high_contrast_active() || !decorated() {
        return;
    }
    let rect = ui.max_rect();
    let painter = ui.painter();
    refresh_backdrop_cache();
    BACKDROP_CACHE.with(|cell| {
        let cell = cell.borrow();
        let Some(cache) = cell.as_ref() else {
            return;
        };
        if let Some(image) = &cache.image {
            paint_image_background(painter, rect, image);
            return;
        }
        if let Some(tint) = cache.tint {
            painter.rect_filled(rect, 0.0, tint);
            return;
        }
        if cache.wallpaper == Wallpaper::Glass {
            glass_backdrop(painter, rect);
        }
    });
}

struct BackdropCache {
    generation: u64,
    image: Option<BackgroundImage>,
    tint: Option<Color32>,
    wallpaper: Wallpaper,
}

thread_local! {
    static BACKDROP_CACHE: RefCell<Option<BackdropCache>> = const { RefCell::new(None) };
}

fn refresh_backdrop_cache() {
    let generation = BACKDROP_GEN.load(Ordering::Acquire);
    BACKDROP_CACHE.with(|cell| {
        let mut cell = cell.borrow_mut();
        if cell
            .as_ref()
            .is_some_and(|cache| cache.generation == generation)
        {
            return;
        }
        let (image, tint, wallpaper) = if high_contrast_active() {
            (None, None, Wallpaper::None)
        } else {
            match CUSTOM.lock() {
                Ok(custom) => match custom.as_ref() {
                    Some(runtime) => (runtime.image.clone(), runtime.tint, runtime.wallpaper),
                    None => (None, None, current_theme().wallpaper()),
                },
                Err(_) => (None, None, current_theme().wallpaper()),
            }
        };
        *cell = Some(BackdropCache {
            generation,
            image,
            tint,
            wallpaper,
        });
    });
}

fn paint_image_background(painter: &egui::Painter, rect: egui::Rect, image: &BackgroundImage) {
    if image.size.x <= 0.0 || image.size.y <= 0.0 {
        return;
    }
    let offset = rect.center() - image.size * 0.5;
    let placed = egui::Rect::from_min_size(offset, image.size);
    let target = match image.fit {
        BackgroundFit::Cover => {
            let scale = (rect.width() / image.size.x).max(rect.height() / image.size.y);
            let size = image.size * scale;
            egui::Rect::from_center_size(rect.center(), size)
        }
        BackgroundFit::Contain => {
            let scale = (rect.width() / image.size.x).min(rect.height() / image.size.y);
            let size = image.size * scale;
            egui::Rect::from_center_size(rect.center(), size)
        }
        BackgroundFit::Center => placed,
    };
    painter.image(
        image.texture.id(),
        target,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    if image.dim > 0 {
        let alpha = (image.dim as f32 * 2.55).round() as u8;
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha(alpha));
    }
}

struct GlassBackdropCache {
    rect: egui::Rect,
    dark: bool,
    mesh: Arc<egui::Mesh>,
}

thread_local! {
    /// One cached glass mesh for the current window rectangle. Resizing
    /// invalidates it; ordinary frames reuse the same `Arc<Mesh>` without
    /// rebuilding gradients and radial blobs.
    static GLASS_BACKDROP: RefCell<Option<GlassBackdropCache>> = const { RefCell::new(None) };
}

fn glass_backdrop(painter: &egui::Painter, rect: egui::Rect) {
    let dark = is_dark();
    let mesh = GLASS_BACKDROP.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(cached) = cache.as_ref() {
            if cached.rect == rect && cached.dark == dark {
                return Arc::clone(&cached.mesh);
            }
        }
        let mesh = Arc::new(build_glass_backdrop(rect, dark));
        *cache = Some(GlassBackdropCache {
            rect,
            dark,
            mesh: Arc::clone(&mesh),
        });
        mesh
    });
    painter.add(egui::Shape::Mesh(mesh));
}

fn build_glass_backdrop(rect: egui::Rect, dark: bool) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    // A calm grey base keeps the iOS feel, while large soft colour glows put
    // something behind the translucent panes so the frosted glass reads as
    // glass instead of flat white on grey. Dark glass mirrors the same layout
    // over a deep slate gradient with richer, dimmer glows.
    let (top_left, top_right, bottom_right, bottom_left) = if dark {
        (
            Color32::from_rgb(25, 27, 34),
            Color32::from_rgb(20, 22, 29),
            Color32::from_rgb(14, 16, 22),
            Color32::from_rgb(23, 25, 32),
        )
    } else {
        (
            Color32::from_rgb(238, 240, 244),
            Color32::from_rgb(226, 229, 235),
            Color32::from_rgb(213, 217, 225),
            Color32::from_rgb(233, 235, 239),
        )
    };
    add_quad_gradient(
        &mut mesh,
        rect,
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    );

    let extent = rect.width().max(rect.height());
    let blobs = if dark {
        [
            (0.08, 0.06, 0.62, Color32::from_rgb(64, 104, 224), 52),
            (0.92, 0.12, 0.56, Color32::from_rgb(128, 92, 214), 46),
            (0.90, 0.94, 0.54, Color32::from_rgb(196, 86, 132), 36),
            (0.04, 0.92, 0.60, Color32::from_rgb(48, 156, 138), 42),
        ]
    } else {
        [
            (0.08, 0.06, 0.62, Color32::from_rgb(127, 168, 255), 34),
            (0.92, 0.12, 0.56, Color32::from_rgb(183, 155, 240), 30),
            (0.90, 0.94, 0.54, Color32::from_rgb(243, 166, 192), 26),
            (0.04, 0.93, 0.60, Color32::from_rgb(143, 217, 200), 30),
        ]
    };
    for (x, y, radius, color, strength) in blobs {
        let center = egui::pos2(
            rect.left() + rect.width() * x,
            rect.top() + rect.height() * y,
        );
        add_blob(&mut mesh, center, extent * radius, alpha(color, strength));
    }

    // A soft top light, like a window reflecting into the glass.
    let top = egui::Rect::from_min_max(
        rect.min,
        egui::pos2(rect.right(), rect.top() + rect.height() * 0.46),
    );
    let light = alpha(Color32::WHITE, if dark { 20 } else { 46 });
    add_quad_gradient(
        &mut mesh,
        top,
        light,
        light,
        Color32::TRANSPARENT,
        Color32::TRANSPARENT,
    );

    // A faint diagonal sheen adds depth without introducing a visible edge.
    let sheen = egui::Rect::from_min_max(
        egui::pos2(rect.left() - rect.width() * 0.2, rect.top()),
        egui::pos2(
            rect.left() + rect.width() * 0.55,
            rect.top() + rect.height() * 0.7,
        ),
    );
    add_blob(
        &mut mesh,
        sheen.center(),
        extent * 0.5,
        alpha(Color32::WHITE, if dark { 12 } else { 18 }),
    );
    mesh
}

fn add_quad_gradient(
    mesh: &mut egui::Mesh,
    rect: egui::Rect,
    top_left: Color32,
    top_right: Color32,
    bottom_right: Color32,
    bottom_left: Color32,
) {
    let base = mesh.vertices.len() as u32;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_top(),
        uv: egui::epaint::WHITE_UV,
        color: top_left,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_top(),
        uv: egui::epaint::WHITE_UV,
        color: top_right,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_bottom(),
        uv: egui::epaint::WHITE_UV,
        color: bottom_right,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_bottom(),
        uv: egui::epaint::WHITE_UV,
        color: bottom_left,
    });
    mesh.add_triangle(base, base + 1, base + 2);
    mesh.add_triangle(base, base + 2, base + 3);
}

fn add_blob(mesh: &mut egui::Mesh, center: egui::Pos2, radius: f32, color: Color32) {
    const SEGMENTS: usize = 32;
    let base = mesh.vertices.len() as u32;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color,
    });
    for index in 0..=SEGMENTS {
        let angle = index as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: center + egui::vec2(angle.cos(), angle.sin()) * radius,
            uv: egui::epaint::WHITE_UV,
            color: Color32::TRANSPARENT,
        });
    }
    for index in 1..=SEGMENTS {
        mesh.add_triangle(base, base + index as u32, base + index as u32 + 1);
    }
}

/// A tinted strip for the current status notice.
pub fn notice_frame(tone: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(alpha(tone, if is_dark() { 22 } else { 14 }))
        .stroke(Stroke::new(1.0_f32, alpha(tone, 34)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 6))
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let files: [(&str, &'static [u8]); 5] = [
        (
            SANS_REGULAR,
            include_bytes!("../../assets/fonts/IBMPlexSans-Regular.ttf").as_slice(),
        ),
        (
            SANS_MEDIUM,
            include_bytes!("../../assets/fonts/IBMPlexSans-Medium.ttf").as_slice(),
        ),
        (
            SANS_SEMIBOLD,
            include_bytes!("../../assets/fonts/IBMPlexSans-SemiBold.ttf").as_slice(),
        ),
        (
            MONO_REGULAR,
            include_bytes!("../../assets/fonts/IBMPlexMono-Regular.ttf").as_slice(),
        ),
        (
            MONO_MEDIUM,
            include_bytes!("../../assets/fonts/IBMPlexMono-Medium.ttf").as_slice(),
        ),
    ];

    for (name, bytes) in files {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }

    prepend(&mut fonts, FontFamily::Proportional, SANS_REGULAR);
    prepend(&mut fonts, FontFamily::Monospace, MONO_REGULAR);

    fonts.families.insert(
        named_family(FAMILY_SANS_MEDIUM),
        vec![SANS_MEDIUM.to_owned(), SANS_REGULAR.to_owned()],
    );
    fonts.families.insert(
        named_family(FAMILY_SANS_SEMIBOLD),
        vec![SANS_SEMIBOLD.to_owned(), SANS_REGULAR.to_owned()],
    );
    fonts.families.insert(
        named_family(FAMILY_MONO_MEDIUM),
        vec![MONO_MEDIUM.to_owned(), MONO_REGULAR.to_owned()],
    );

    ctx.set_fonts(fonts);
}

fn prepend(fonts: &mut FontDefinitions, family: FontFamily, name: &str) {
    let entries = fonts.families.entry(family).or_default();
    entries.retain(|entry| entry != name);
    entries.insert(0, name.to_owned());
}

fn install_style(ctx: &egui::Context) {
    let base = ctx.style_of(egui::Theme::Light);
    let style = build_style((*base).clone(), palette());

    ctx.set_style_of(egui::Theme::Light, style.clone());
    ctx.set_style_of(egui::Theme::Dark, style);
}

fn build_style(mut style: egui::Style, palette: Palette) -> egui::Style {
    style.animation_time = motion_time(0.14);
    style.spacing.item_spacing = Vec2::new(8.0, 4.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.spacing.interact_size = Vec2::new(46.0, 32.0);
    style.spacing.slider_width = 200.0;
    style.spacing.menu_margin = Margin::same(10);
    style.spacing.window_margin = Margin::same(18);
    style.spacing.indent = 16.0;
    style.spacing.scroll = egui::style::ScrollStyle::thin();

    style.text_styles.insert(TextStyle::Small, sans(12.0));
    style.text_styles.insert(TextStyle::Body, sans(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, sans_medium(13.0));
    style.text_styles.insert(TextStyle::Monospace, mono(12.0));
    style
        .text_styles
        .insert(TextStyle::Heading, sans_semibold(22.0));

    style.visuals = visuals(palette);
    style
}

fn visuals(palette: Palette) -> egui::Visuals {
    let Palette {
        dark,
        bg,
        panel,
        input,
        line,
        text,
        warning,
        danger,
        accent,
        ..
    } = palette;

    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.dark_mode = dark;
    visuals.panel_fill = bg;
    // Popups and menus need a compact, readable surface above the glass
    // rather than the same translucent fill as the cards behind them.
    visuals.window_fill = if palette.glass {
        if dark {
            Color32::from_rgb(38, 40, 48)
        } else {
            Color32::from_rgb(249, 249, 251)
        }
    } else {
        panel
    };
    visuals.faint_bg_color = input;
    visuals.extreme_bg_color = if palette.glass {
        Color32::TRANSPARENT
    } else {
        panel
    };
    visuals.code_bg_color = input;
    visuals.window_stroke = Stroke::new(
        1.0_f32,
        if palette.glass {
            if dark {
                alpha(Color32::WHITE, 42)
            } else {
                alpha(Color32::BLACK, 36)
            }
        } else {
            line
        },
    );
    visuals.window_corner_radius = CornerRadius::same(if palette.glass {
        GLASS_DIALOG_RADIUS
    } else {
        DIALOG_RADIUS
    });
    visuals.window_shadow = shadow_for(dark);
    visuals.popup_shadow = shadow_for(dark);
    visuals.menu_corner_radius = CornerRadius::same(12);
    visuals.hyperlink_color = accent;
    visuals.warn_fg_color = warning;
    visuals.error_fg_color = danger;
    visuals.selection.bg_fill = alpha(accent, if dark { 64 } else { 40 });
    visuals.selection.stroke = Stroke::new(1.0_f32, accent);
    visuals.slider_trailing_fill = true;
    visuals.text_cursor.stroke = Stroke::new(1.5_f32, accent);

    let widget_radius = if palette.glass { 11 } else { 8 };
    let glass_base = if dark { GLASS_DARK } else { Color32::WHITE };
    let idle_fill = if palette.glass {
        alpha(glass_base, glass_alpha(65.0, 1.65))
    } else {
        input
    };
    let idle_stroke = Stroke::new(
        1.0_f32,
        if palette.glass {
            if dark {
                alpha(Color32::WHITE, 34)
            } else {
                alpha(Color32::BLACK, 24)
            }
        } else {
            line
        },
    );

    let mut widgets = visuals.widgets.clone();
    widgets.noninteractive = egui::style::WidgetVisuals {
        bg_fill: if palette.glass {
            alpha(glass_base, glass_alpha(20.0, 0.95))
        } else {
            bg
        },
        weak_bg_fill: if palette.glass {
            alpha(glass_base, glass_alpha(20.0, 0.95))
        } else {
            bg
        },
        bg_stroke: Stroke::NONE,
        corner_radius: CornerRadius::same(8),
        fg_stroke: Stroke::new(1.0_f32, text),
        expansion: 0.0,
    };
    widgets.inactive = egui::style::WidgetVisuals {
        bg_fill: idle_fill,
        weak_bg_fill: idle_fill,
        bg_stroke: idle_stroke,
        corner_radius: CornerRadius::same(widget_radius),
        fg_stroke: Stroke::new(1.0_f32, text),
        expansion: 0.0,
    };
    widgets.hovered = egui::style::WidgetVisuals {
        bg_fill: if palette.glass {
            alpha(mix(glass_base, accent, 0.12), glass_alpha(120.0, 1.55))
        } else {
            mix(input, accent, if dark { 0.14 } else { 0.08 })
        },
        weak_bg_fill: if palette.glass {
            alpha(mix(glass_base, accent, 0.12), glass_alpha(120.0, 1.55))
        } else {
            mix(input, accent, if dark { 0.14 } else { 0.08 })
        },
        bg_stroke: Stroke::new(1.0_f32, alpha(accent, 170)),
        corner_radius: CornerRadius::same(widget_radius),
        fg_stroke: Stroke::new(1.0_f32, text),
        expansion: 0.0,
    };
    let active_alpha = if palette.glass {
        44
    } else if dark {
        52
    } else {
        26
    };
    widgets.active = egui::style::WidgetVisuals {
        bg_fill: alpha(accent, active_alpha),
        weak_bg_fill: alpha(accent, active_alpha),
        bg_stroke: Stroke::new(1.0_f32, accent),
        corner_radius: CornerRadius::same(widget_radius),
        fg_stroke: Stroke::new(1.0_f32, text),
        expansion: 0.0,
    };
    widgets.open = egui::style::WidgetVisuals {
        bg_fill: if palette.glass {
            alpha(mix(glass_base, accent, 0.16), glass_alpha(130.0, 1.55))
        } else {
            mix(input, accent, if dark { 0.18 } else { 0.10 })
        },
        weak_bg_fill: if palette.glass {
            alpha(mix(glass_base, accent, 0.16), glass_alpha(130.0, 1.55))
        } else {
            mix(input, accent, if dark { 0.18 } else { 0.10 })
        },
        bg_stroke: Stroke::new(1.0_f32, accent),
        corner_radius: CornerRadius::same(widget_radius),
        fg_stroke: Stroke::new(1.0_f32, text),
        expansion: 0.0,
    };
    visuals.widgets = widgets;

    visuals
}

fn shadow_for(dark: bool) -> Shadow {
    Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 120 } else { 38 }),
    }
}

fn named_family(name: &str) -> FontFamily {
    FontFamily::Name(Arc::from(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    static THEME_TEST_LOCK: Mutex<()> = Mutex::new(());

    struct ThemeStateReset;

    impl Drop for ThemeStateReset {
        fn drop(&mut self) {
            HIGH_CONTRAST.store(false, Ordering::Relaxed);
            REDUCE_MOTION.store(false, Ordering::Relaxed);
            GLASS_OPACITY.store(55, Ordering::Relaxed);
            GLASS_TRANSPARENCY.store(0, Ordering::Relaxed);
            if let Ok(mut custom) = CUSTOM.lock() {
                *custom = None;
            }
            CURRENT.store(Theme::Paper.index(), Ordering::Relaxed);
            publish_theme_state();
            BACKDROP_CACHE.with(|cell| *cell.borrow_mut() = None);
            GLASS_BACKDROP.with(|cell| *cell.borrow_mut() = None);
        }
    }

    fn lock_theme_state() -> (std::sync::MutexGuard<'static, ()>, ThemeStateReset) {
        let guard = THEME_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (guard, ThemeStateReset)
    }

    fn custom_theme(background: ThemeBackground) -> CustomTheme {
        CustomTheme {
            id: 7,
            name: "Test".to_string(),
            base: Theme::Paper,
            accent: [1, 2, 3],
            glass: false,
            transparency: 0,
            background,
            fit: BackgroundFit::Cover,
            dim: 10,
        }
    }

    #[test]
    fn published_palette_tracks_custom_theme_and_high_contrast() {
        let _test = lock_theme_state();
        let ctx = egui::Context::default();
        install(&ctx, Theme::Paper);
        assert_eq!(palette(), PAPER);
        assert!(!decorated());
        assert!(!glass());

        let custom = custom_theme(ThemeBackground::Color([20, 30, 40]));
        assert!(install_custom(&ctx, &custom).is_none());
        let custom_palette = palette();
        assert_eq!(custom_palette.accent, Color32::from_rgb(1, 2, 3));
        assert!(decorated());
        assert!(!glass());

        let generation = BACKDROP_GEN.load(Ordering::Acquire);
        set_high_contrast(true);
        assert_eq!(palette(), HIGH_CONTRAST_LIGHT);
        assert!(!decorated(), "high contrast must suppress decorations");
        assert!(
            BACKDROP_GEN.load(Ordering::Acquire) > generation,
            "high contrast must invalidate the cached backdrop"
        );

        let generation = BACKDROP_GEN.load(Ordering::Acquire);
        set_high_contrast(false);
        assert_eq!(palette(), custom_palette);
        assert!(decorated());
        assert!(BACKDROP_GEN.load(Ordering::Acquire) > generation);

        // Switching back to a built-in clears the custom palette and flags.
        set_theme(&ctx, Theme::Paper);
        assert_eq!(palette(), PAPER);
        assert!(!decorated());
    }

    #[test]
    fn backdrop_cache_refreshes_with_theme_generation() {
        let _test = lock_theme_state();
        let ctx = egui::Context::default();
        BACKDROP_CACHE.with(|cell| *cell.borrow_mut() = None);

        install(&ctx, Theme::Paper);
        refresh_backdrop_cache();
        let (generation, image, tint, wallpaper) = BACKDROP_CACHE.with(|cell| {
            let cell = cell.borrow();
            let cache = cell.as_ref().expect("backdrop cache populated");
            (
                cache.generation,
                cache.image.is_some(),
                cache.tint,
                cache.wallpaper,
            )
        });
        assert_eq!(generation, BACKDROP_GEN.load(Ordering::Acquire));
        assert!(!image);
        assert_eq!(tint, None);
        assert_eq!(wallpaper, Wallpaper::None);

        set_theme(&ctx, Theme::LiquidGlass);
        let liquid_generation = BACKDROP_GEN.load(Ordering::Acquire);
        assert!(liquid_generation > generation);
        refresh_backdrop_cache();
        BACKDROP_CACHE.with(|cell| {
            let cell = cell.borrow();
            let cache = cell.as_ref().unwrap();
            assert_eq!(cache.generation, liquid_generation);
            assert_eq!(cache.wallpaper, Wallpaper::Glass);
        });

        let custom = custom_theme(ThemeBackground::Color([20, 30, 40]));
        assert!(install_custom(&ctx, &custom).is_none());
        refresh_backdrop_cache();
        BACKDROP_CACHE.with(|cell| {
            let cell = cell.borrow();
            let cache = cell.as_ref().unwrap();
            assert_eq!(cache.generation, BACKDROP_GEN.load(Ordering::Acquire));
            assert_eq!(cache.tint, Some(Color32::from_rgb(20, 30, 40)));
            assert_eq!(cache.wallpaper, Wallpaper::None);
        });

        set_high_contrast(true);
        refresh_backdrop_cache();
        BACKDROP_CACHE.with(|cell| {
            let cell = cell.borrow();
            let cache = cell.as_ref().unwrap();
            assert_eq!(cache.generation, BACKDROP_GEN.load(Ordering::Acquire));
            assert_eq!(cache.tint, None);
            assert_eq!(cache.wallpaper, Wallpaper::None);
            assert!(cache.image.is_none());
        });
    }

    #[test]
    fn glass_transparency_scales_panels_and_liquid_glass_starts_slightly_clear() {
        let _test = lock_theme_state();
        let ctx = egui::Context::default();
        install(&ctx, Theme::LiquidGlass);
        assert_eq!(transparency(), 15);
        let expected = ((65.0_f32 + 1.4 * 55.0) * 0.85).round() as u8;
        assert_eq!(glass_alpha(65.0, 1.4), expected);

        let mut custom = custom_theme(ThemeBackground::None);
        custom.glass = true;
        custom.transparency = 40;
        assert!(install_custom(&ctx, &custom).is_none());
        assert_eq!(transparency(), 40);
        let expected = ((65.0_f32 + 1.4 * 55.0) * 0.60).round() as u8;
        assert_eq!(glass_alpha(65.0, 1.4), expected);

        set_high_contrast(true);
        assert_eq!(transparency(), 0);
        set_high_contrast(false);
        assert_eq!(transparency(), 40);
    }

    #[test]
    fn background_texture_cache_reuses_decoded_image() {
        let _test = lock_theme_state();
        let ctx = egui::Context::default();
        let directory =
            std::env::temp_dir().join(format!("v-autoclicker-bg-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("background.png");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255]))
            .save(&path)
            .unwrap();

        let first = load_background(&ctx, &path, BackgroundFit::Cover, 0).unwrap();
        let second = load_background(&ctx, &path, BackgroundFit::Contain, 25).unwrap();
        assert_eq!(first.texture.id(), second.texture.id());
        assert_eq!(second.size, Vec2::new(8.0, 8.0));
        assert_eq!(second.fit, BackgroundFit::Contain);
        assert_eq!(second.dim, 25);

        // A changed file invalidates the per-context cache and redecodes.
        image::RgbaImage::from_pixel(16, 8, image::Rgba([0, 255, 0, 255]))
            .save(&path)
            .unwrap();
        let third = load_background(&ctx, &path, BackgroundFit::Cover, 0).unwrap();
        assert_ne!(third.texture.id(), first.texture.id());
        assert_eq!(third.size, Vec2::new(16.0, 8.0));

        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn high_contrast_overrides_light_and_dark_palettes() {
        let light = high_contrast_palette(PAPER, true);
        assert!(!light.dark);
        assert!(!light.glass);
        assert_eq!(light.bg, Color32::from_rgb(255, 255, 255));
        assert_eq!(light.text, Color32::from_rgb(0, 0, 0));
        assert_ne!(light.accent, PAPER.accent);

        let dark = high_contrast_palette(OCEAN, true);
        assert!(dark.dark);
        assert!(!dark.glass);
        assert_eq!(dark.bg, Color32::from_rgb(0, 0, 0));
        assert_eq!(dark.text, Color32::from_rgb(255, 255, 255));
        assert_ne!(dark.accent, OCEAN.accent);

        assert_eq!(high_contrast_palette(PAPER, false), PAPER);
        assert_eq!(high_contrast_palette(OCEAN, false), OCEAN);
    }

    #[test]
    fn high_contrast_removes_glass_and_custom_decorations() {
        for theme in Theme::ALL {
            let normal = palette_for(theme);
            let contrast = high_contrast_palette(normal, true);
            assert!(!contrast.glass, "{} must be solid", theme.as_str());
            assert_eq!(contrast.dark, normal.dark);
        }

        let glass_theme = CustomTheme {
            id: 1,
            name: "Glass".to_string(),
            base: Theme::Paper,
            accent: [1, 2, 3],
            glass: true,
            transparency: 25,
            background: ThemeBackground::Color([20, 30, 40]),
            fit: BackgroundFit::Cover,
            dim: 10,
        };
        let mut runtime = RuntimeTheme::resolve(&glass_theme);
        assert!(runtime.palette.glass);
        assert_eq!(runtime.wallpaper, Wallpaper::None);
        assert!(runtime.tint.is_some());
        suppress_decorations(&mut runtime, true);
        assert_eq!(runtime.wallpaper, Wallpaper::None);
        assert!(runtime.tint.is_none());
        assert!(runtime.image.is_none());
        assert!(!high_contrast_palette(runtime.palette, true).glass);
        assert_eq!(runtime.palette.accent, Color32::from_rgb(1, 2, 3));

        let mut with_wallpaper = RuntimeTheme::resolve(&CustomTheme {
            background: ThemeBackground::None,
            ..glass_theme
        });
        assert_eq!(with_wallpaper.wallpaper, Wallpaper::Glass);
        suppress_decorations(&mut with_wallpaper, false);
        assert_eq!(with_wallpaper.wallpaper, Wallpaper::Glass);
        suppress_decorations(&mut with_wallpaper, true);
        assert_eq!(with_wallpaper.wallpaper, Wallpaper::None);
    }
}
