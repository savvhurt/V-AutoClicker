use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context as _, Result};
use egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, TextStyle, Vec2,
};

use super::config::{BackgroundFit, CustomTheme, Theme, ThemeBackground, Wallpaper};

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
static CUSTOM: Mutex<Option<RuntimeTheme>> = Mutex::new(None);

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

fn with_high_contrast(palette: Palette) -> Palette {
    high_contrast_palette(palette, high_contrast_active())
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
}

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

/// Loads the custom background into a GPU texture. Images larger than 2560 px
/// on their longest side are downscaled so a 4K wallpaper cannot stall the UI
/// or exhaust memory.
fn load_background(
    ctx: &egui::Context,
    path: &Path,
    fit: BackgroundFit,
    dim: u8,
) -> Result<BackgroundImage> {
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
    Ok(BackgroundImage {
        texture,
        size: Vec2::new(width as f32, height as f32),
        fit,
        dim: dim.min(80),
    })
}

fn apply_theme(ctx: &egui::Context, theme: Theme) {
    if let Ok(mut custom) = CUSTOM.lock() {
        *custom = None;
    }
    CURRENT.store(theme.index(), Ordering::Relaxed);
    install_style(ctx);
    ctx.set_theme(theme_preference(theme));
}

pub fn install(ctx: &egui::Context, theme: Theme) {
    install_fonts(ctx);
    apply_theme(ctx, theme);
}

pub fn set_theme(ctx: &egui::Context, theme: Theme) {
    apply_theme(ctx, theme);
    ctx.request_repaint();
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
    if let Ok(mut slot) = CUSTOM.lock() {
        *slot = Some(runtime);
    }
    CURRENT.store(custom.base.index(), Ordering::Relaxed);
    install_style(ctx);
    ctx.set_theme(if dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    ctx.request_repaint();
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
    HIGH_CONTRAST.store(enabled, Ordering::Relaxed);
}

/// Turns hover and transition animations on or off.
pub fn set_reduce_motion(ctx: &egui::Context, reduce: bool) {
    REDUCE_MOTION.store(reduce, Ordering::Relaxed);
    install_style(ctx);
    ctx.request_repaint();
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
    GLASS_OPACITY.store(value.clamp(10, 100), Ordering::Relaxed);
    install_style(ctx);
    ctx.request_repaint();
}

fn glass_alpha(base: f32, scale: f32) -> u8 {
    let opacity = GLASS_OPACITY.load(Ordering::Relaxed) as f32;
    (base + scale * opacity).round().clamp(0.0, 255.0) as u8
}

const GLASS_DARK: Color32 = Color32::from_rgb(34, 36, 42);

/// Base tone for translucent glass layers: white on light glass, deep
/// charcoal on glass built over a dark palette.
fn glass_base() -> Color32 {
    if palette().dark {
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
    if palette().dark {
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
    let base = CUSTOM
        .lock()
        .ok()
        .and_then(|custom| custom.as_ref().map(|runtime| runtime.palette))
        .unwrap_or_else(|| palette_for(current_theme()));
    with_high_contrast(base)
}

pub fn panel() -> Color32 {
    palette().panel
}

pub fn input() -> Color32 {
    if palette().glass {
        glass_surface(70.0, 1.15)
    } else {
        palette().input
    }
}

/// Slightly denser fill for editable fields and popup surfaces, where text
/// needs a calmer base than the surrounding card glass.
pub fn field() -> Color32 {
    if palette().glass {
        glass_surface(95.0, 1.3)
    } else {
        palette().input
    }
}

pub fn line() -> Color32 {
    if palette().glass {
        // A dark hairline reads on pale glass; on dark glass the hairline has
        // to flip to white or it vanishes into the charcoal pane.
        if palette().dark {
            alpha(Color32::WHITE, 36)
        } else {
            alpha(Color32::BLACK, 30)
        }
    } else {
        palette().line
    }
}

pub fn line_soft() -> Color32 {
    if palette().glass {
        if palette().dark {
            alpha(Color32::WHITE, 24)
        } else {
            alpha(Color32::BLACK, 20)
        }
    } else {
        palette().line_soft
    }
}

pub fn glass() -> bool {
    palette().glass
}

pub fn is_dark() -> bool {
    palette().dark
}

/// A low-contrast inset used for stat strips and other grouped information.
pub fn inset() -> Color32 {
    if palette().glass {
        if palette().dark {
            alpha(Color32::BLACK, glass_alpha(40.0, 0.7))
        } else {
            glass_surface(50.0, 0.7)
        }
    } else if palette().dark {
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
    if high_contrast_active() {
        return false;
    }
    if let Ok(custom) = CUSTOM.lock() {
        if let Some(runtime) = custom.as_ref() {
            return runtime.image.is_some()
                || runtime.tint.is_some()
                || runtime.wallpaper != Wallpaper::None;
        }
    }
    current_theme().wallpaper() != Wallpaper::None
}

pub fn text() -> Color32 {
    palette().text
}

pub fn muted() -> Color32 {
    palette().muted
}

pub fn dim() -> Color32 {
    palette().dim
}

pub fn accent() -> Color32 {
    palette().accent
}

/// Darker accent variant for small blue text on pale glass. The bright system
/// blue stays reserved for fills, glyphs and focus rings.
pub fn accent_ink() -> Color32 {
    if palette().glass && palette().dark {
        mix(palette().accent, Color32::WHITE, 0.35)
    } else if palette().glass {
        Color32::from_rgb(0, 102, 204)
    } else {
        palette().accent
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
    on_color(palette().accent)
}

pub fn warning() -> Color32 {
    palette().warning
}

pub fn danger() -> Color32 {
    palette().danger
}

/// Fill for the root central panel. In the glass theme it stays transparent
/// so [`paint_backdrop`] shows through; other themes keep the flat background.
pub fn backdrop_fill() -> Color32 {
    if decorated() {
        Color32::TRANSPARENT
    } else {
        palette().bg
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
    shadow_for(palette().dark)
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
    if palette().glass {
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
                color: Color32::from_black_alpha(if palette().dark { 64 } else { 22 }),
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
            color: Color32::from_black_alpha(if palette().dark { 44 } else { 16 }),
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
    if palette().glass {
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
    let dark = palette().dark;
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
    Color32::from_black_alpha(if palette().glass {
        if palette().dark { 150 } else { 120 }
    } else {
        140
    })
}

/// Frame for modal dialogs. Glass gets a denser frosted pane than a card so
/// it stays readable over the dimmed backdrop.
pub fn dialog() -> egui::Frame {
    if palette().glass {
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
                color: Color32::from_black_alpha(if palette().dark { 110 } else { 52 }),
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
    if palette().glass {
        paint_glass_edge(&ctx.layer_painter(layer), rect, GLASS_DIALOG_RADIUS);
    }
}

/// Paints the simulated glass wallpaper. Themes without a wallpaper keep
/// their flat fill, so this is a no-op for them.
pub fn paint_backdrop(ui: &egui::Ui) {
    if high_contrast_active() {
        return;
    }
    let rect = ui.max_rect();
    let painter = ui.painter();

    if let Ok(custom) = CUSTOM.lock() {
        if let Some(runtime) = custom.as_ref() {
            if let Some(image) = &runtime.image {
                paint_image_background(painter, rect, image);
                return;
            }
            if let Some(tint) = runtime.tint {
                painter.rect_filled(rect, 0.0, tint);
                return;
            }
            if runtime.wallpaper == Wallpaper::Glass {
                glass_backdrop(painter, rect);
            }
            return;
        }
    }

    match current_theme().wallpaper() {
        Wallpaper::Glass => glass_backdrop(painter, rect),
        Wallpaper::None => {}
    }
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

fn glass_backdrop(painter: &egui::Painter, rect: egui::Rect) {
    let dark = palette().dark;
    // A calm grey base keeps the iOS feel, while large soft colour glows put
    // something behind the translucent panes so the frosted glass reads as
    // glass instead of flat white on grey. Dark glass mirrors the same layout
    // over a deep slate gradient with richer, dimmer glows.
    if dark {
        quad_gradient(
            painter,
            rect,
            Color32::from_rgb(25, 27, 34),
            Color32::from_rgb(20, 22, 29),
            Color32::from_rgb(14, 16, 22),
            Color32::from_rgb(23, 25, 32),
        );
    } else {
        quad_gradient(
            painter,
            rect,
            Color32::from_rgb(238, 240, 244),
            Color32::from_rgb(226, 229, 235),
            Color32::from_rgb(213, 217, 225),
            Color32::from_rgb(233, 235, 239),
        );
    }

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
        blob(painter, center, extent * radius, alpha(color, strength));
    }

    // A soft top light, like a window reflecting into the glass.
    vertical_gradient(
        painter,
        egui::Rect::from_min_max(
            rect.min,
            egui::pos2(rect.right(), rect.top() + rect.height() * 0.46),
        ),
        alpha(Color32::WHITE, if dark { 20 } else { 46 }),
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
    blob(
        painter,
        sheen.center(),
        extent * 0.5,
        alpha(Color32::WHITE, if dark { 12 } else { 18 }),
    );
}

fn quad_gradient(
    painter: &egui::Painter,
    rect: egui::Rect,
    top_left: Color32,
    top_right: Color32,
    bottom_right: Color32,
    bottom_left: Color32,
) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top_left);
    mesh.colored_vertex(rect.right_top(), top_right);
    mesh.colored_vertex(rect.right_bottom(), bottom_right);
    mesh.colored_vertex(rect.left_bottom(), bottom_left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

fn vertical_gradient(painter: &egui::Painter, rect: egui::Rect, top: Color32, bottom: Color32) {
    quad_gradient(painter, rect, top, top, bottom, bottom);
}

fn blob(painter: &egui::Painter, center: egui::Pos2, radius: f32, color: Color32) {
    const SEGMENTS: usize = 32;
    let mut mesh = egui::Mesh::default();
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
        mesh.add_triangle(0, index as u32, index as u32 + 1);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// A tinted strip for the current status notice.
pub fn notice_frame(tone: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(alpha(tone, if palette().dark { 22 } else { 14 }))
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
