use egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Painter, Pos2, Rect, Response,
    RichText, Sense, Shape, Stroke, TextStyle, Ui, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};

use crate::i18n;

use super::theme;

pub const FIELD_WIDTH: f32 = 84.0;
pub const FIELD_HEIGHT: f32 = 30.0;
const FIELD_PADDING: f32 = 5.0;
/// Fixed width reserved for the unit label just outside a numeric field.
/// Reserving the same slot for `CPS`, `MS`, `%`, `X` and `Y` keeps every field
/// box and slider end aligned instead of shifting with the suffix width.
const SUFFIX_SLOT: f32 = 22.0;
const INPUT_GAP: f32 = 4.0;

/// Height shared by setting rows and their controls.
pub const ROW_HEIGHT: f32 = 32.0;
pub const ROW_RADIUS: u8 = 10;

/// Widths of a numeric field. The compact variant keeps the value readable but
/// frees enough room for the step buttons in the narrow Simple layout.
#[derive(Clone, Copy)]
struct FieldMetrics {
    value: f32,
    gap: f32,
    suffix: f32,
    steps: f32,
}

/// Width of the stacked `+`/`-` buttons that sit right of every parameter
/// field. It is deliberately narrow: the buttons replace the old unit slot,
/// so adding them does not shrink the slider track.
const STEP_COLUMN: f32 = 24.0;
const STEP_GAP: f32 = 2.0;

const STANDARD_FIELD: FieldMetrics = FieldMetrics {
    value: FIELD_WIDTH,
    gap: INPUT_GAP,
    suffix: 0.0,
    steps: STEP_COLUMN,
};

const COMPACT_FIELD: FieldMetrics = FieldMetrics {
    value: 58.0,
    gap: 3.0,
    suffix: 0.0,
    steps: STEP_COLUMN,
};

/// Coordinate fields keep their `X`/`Y` tag but have no step buttons: sequence
/// rows already hold two fields plus the pipette and delete controls.
const COORDINATE_FIELD: FieldMetrics = FieldMetrics {
    value: FIELD_WIDTH,
    gap: INPUT_GAP,
    suffix: SUFFIX_SLOT,
    steps: 0.0,
};

impl FieldMetrics {
    fn width(self) -> f32 {
        self.value + self.gap + self.suffix + self.steps
    }
}

/// Width and height of the single Simple/Advanced toggle button.
pub const LAYOUT_TOGGLE_WIDTH: f32 = 108.0;
pub const LAYOUT_TOGGLE_HEIGHT: f32 = 29.0;
pub const SETTINGS_BUTTON_WIDTH: f32 = 124.0;
pub const SETTINGS_BUTTON_HEIGHT: f32 = 29.0;

/// Pill-shaped settings trigger used by the unified layout. It carries a
/// painted gear so it reads as a primary navigation control rather than a
/// regular field.
pub fn settings_button(ui: &mut Ui, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(SETTINGS_BUTTON_WIDTH, SETTINGS_BUTTON_HEIGHT),
        Sense::click(),
    );
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("settings_hover"),
        response.hovered(),
        theme::motion_time(0.16),
    );

    let painter = ui.painter();
    let radius = CornerRadius::same(11);
    painter.rect_filled(
        rect,
        radius,
        if theme::glass() {
            theme::glass_surface(120.0 + 60.0 * hover, 0.95)
        } else {
            theme::mix(theme::field(), theme::accent(), 0.14 + 0.12 * hover)
        },
    );
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(
            1.0_f32,
            theme::alpha(theme::accent(), (95.0 + 130.0 * hover).round() as u8),
        ),
        egui::StrokeKind::Inside,
    );

    let icon_rect =
        Rect::from_center_size(pos2(rect.left() + 19.0, rect.center().y), vec2(15.0, 15.0));
    paint_icon(painter, Icon::Settings, icon_rect, theme::accent());
    let galley = painter.layout_no_wrap(label.to_owned(), theme::sans_medium(11.5), theme::text());
    painter.galley(
        pos2(rect.left() + 33.0, rect.center().y - galley.size().y * 0.5),
        galley,
        theme::text(),
    );
    response
}

/// Single-button layout toggle. Shows the active layout and swaps it on click.
pub fn layout_toggle(ui: &mut Ui, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(LAYOUT_TOGGLE_WIDTH, LAYOUT_TOGGLE_HEIGHT),
        Sense::click(),
    );
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("layout_toggle_hover"),
        response.hovered(),
        theme::motion_time(0.16),
    );

    let painter = ui.painter();
    let radius = CornerRadius::same(10);
    painter.rect_filled(
        rect,
        radius,
        if theme::glass() {
            theme::glass_surface(120.0 + 50.0 * hover, 0.72)
        } else {
            theme::mix(theme::field(), theme::accent(), 0.12 * hover)
        },
    );
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(
            1.0_f32,
            theme::alpha(theme::accent(), (70.0 + 100.0 * hover).round() as u8),
        ),
        egui::StrokeKind::Inside,
    );

    let color = theme::text();
    let galley = painter.layout_no_wrap(label.to_owned(), theme::sans_medium(11.0), color);
    painter.galley(
        pos2(rect.left() + 12.0, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    paint_swap_icon(
        painter,
        pos2(rect.right() - 13.0, rect.center().y),
        theme::accent(),
    );

    response
}

/// Click sensing for controls that turn inert when the row is disabled.
fn click_sense(enabled: bool) -> Sense {
    if enabled {
        Sense::click()
    } else {
        Sense::hover()
    }
}

/// Adds the pointing-hand cursor only while a control is enabled.
fn pointer_when_enabled(response: Response, enabled: bool) -> Response {
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Paints a pre-laid-out galley centred on `center`.
fn paint_centered(
    painter: &Painter,
    center: Pos2,
    galley: std::sync::Arc<egui::Galley>,
    color: Color32,
) {
    painter.galley(center - galley.size() * 0.5, galley, color);
}

fn paint_swap_icon(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.1_f32, color);
    let half = 3.4;
    let y = 1.9;
    painter.line_segment(
        [center + vec2(-half, -y), center + vec2(half - 1.2, -y)],
        stroke,
    );
    painter.line_segment(
        [
            center + vec2(half - 2.1, -y - 1.3),
            center + vec2(half - 1.0, -y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            center + vec2(half - 2.1, -y + 1.3),
            center + vec2(half - 1.0, -y),
        ],
        stroke,
    );
    painter.line_segment(
        [center + vec2(-half + 1.2, y), center + vec2(half, y)],
        stroke,
    );
    painter.line_segment(
        [
            center + vec2(-half + 2.1, y - 1.3),
            center + vec2(-half + 1.0, y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            center + vec2(-half + 2.1, y + 1.3),
            center + vec2(-half + 1.0, y),
        ],
        stroke,
    );
}

/// Size of the small always-on-top pin button.
pub const PIN_BUTTON_SIZE: f32 = 26.0;

/// A small pin that toggles the always-on-top window level.
pub fn pin_button(ui: &mut Ui, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(PIN_BUTTON_SIZE), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("pin_hover"),
        response.hovered(),
        theme::motion_time(0.16),
    );

    let painter = ui.painter();
    if active || hover > 0.01 {
        let alpha = if active {
            30
        } else {
            (12.0 * hover).round() as u8
        };
        painter.rect_filled(
            rect,
            CornerRadius::same(7),
            theme::alpha(theme::accent(), alpha),
        );
    }

    let color = if active {
        theme::accent()
    } else if hover > 0.5 {
        theme::text()
    } else {
        theme::muted()
    };
    let center = rect.center();
    let head = center + vec2(0.0, -4.0);
    painter.circle_filled(head, 2.8, color);
    painter.add(egui::Shape::convex_polygon(
        vec![
            head + vec2(-2.6, 1.2),
            head + vec2(2.6, 1.2),
            center + vec2(0.0, 2.4),
        ],
        color,
        Stroke::NONE,
    ));
    painter.line_segment(
        [center + vec2(0.0, 2.0), center + vec2(0.0, 7.0)],
        Stroke::new(1.4_f32, color),
    );

    response
}

pub fn power_button(ui: &mut Ui, active: bool, busy: bool, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let response = if busy {
        response
    } else {
        response.on_hover_cursor(CursorIcon::PointingHand)
    };

    let ctx = ui.ctx().clone();
    let hover_t = ctx.animate_bool_with_time(
        response.id.with("hover"),
        response.hovered() && !busy,
        theme::motion_time(0.16),
    );
    let active_t =
        ctx.animate_bool_with_time(response.id.with("active"), active, theme::motion_time(0.20));
    let time = ctx.input(|input| input.time) as f32;

    let center = rect.center();
    let radius = size * 0.40;
    let outer = size * 0.06;
    let painter = ui.painter();

    if hover_t > 0.01 {
        painter.circle_filled(
            center,
            radius,
            theme::alpha(theme::text(), (5.0 * hover_t) as u8),
        );
    }
    if active_t > 0.01 {
        painter.circle_filled(
            center,
            radius,
            theme::alpha(theme::accent(), (255.0 * active_t) as u8),
        );
        painter.circle_stroke(
            center,
            radius + outer,
            Stroke::new(
                1.0_f32,
                theme::alpha(theme::accent(), (46.0 * active_t) as u8),
            ),
        );
    }

    let ring = theme::mix(
        theme::text(),
        theme::mix(theme::accent(), theme::text(), 0.3),
        active_t,
    );
    painter.circle_stroke(center, radius, Stroke::new(1.2 + hover_t * 0.4, ring));

    let glyph = theme::mix(theme::text(), theme::on_accent(), active_t);
    paint_power_glyph(
        painter,
        center,
        radius * 0.36,
        glyph,
        (size * 0.021).max(1.8),
    );

    if busy {
        arc(
            painter,
            center,
            radius + outer + size * 0.03,
            time * 3.2,
            time * 3.2 + 1.5,
            Stroke::new(1.5_f32, theme::accent()),
        );
    }

    response
}

pub fn paint_power_glyph(painter: &Painter, center: Pos2, radius: f32, color: Color32, width: f32) {
    let stroke = Stroke::new(width, color);
    arc(painter, center, radius, -0.87, 4.01, stroke);
    painter.line_segment(
        [
            center + vec2(0.0, -radius * 1.24),
            center + vec2(0.0, -radius * 0.18),
        ],
        stroke,
    );
}

pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    selected: &mut T,
    options: &[(T, String)],
) -> bool {
    segmented_impl(ui, id_salt, selected, options, 32.0)
}

fn segmented_impl<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    selected: &mut T,
    options: &[(T, String)],
    height: f32,
) -> bool {
    if options.is_empty() {
        return false;
    }

    let count = options.len();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let response = ui
        .interact(rect, ui.make_persistent_id(id_salt), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let segment_width = rect.width() / count as f32;
    let index_at = |position: Pos2| -> usize {
        ((position.x - rect.left()) / segment_width)
            .floor()
            .clamp(0.0, (count - 1) as f32) as usize
    };

    let pointer = ui.ctx().pointer_hover_pos();
    let hovered = pointer.and_then(|position| {
        if rect.contains(position) {
            Some(index_at(position))
        } else {
            None
        }
    });

    let mut clicked = None;
    if response.clicked() {
        if let Some(position) = response.interact_pointer_pos() {
            if rect.contains(position) {
                clicked = Some(index_at(position));
            }
        }
    }

    let before = *selected;
    let glass = theme::glass();
    let radius = CornerRadius::same(10);
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        radius,
        if glass {
            theme::glass_surface(30.0, 1.02)
        } else {
            theme::alpha(theme::input(), 155)
        },
    );
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(
            1.0_f32,
            if glass {
                if theme::is_dark() {
                    theme::alpha(Color32::WHITE, 38)
                } else {
                    theme::alpha(Color32::WHITE, 170)
                }
            } else {
                theme::line_soft()
            },
        ),
        egui::StrokeKind::Inside,
    );

    for (index, (value, label)) in options.iter().enumerate() {
        let segment = Rect::from_min_size(
            pos2(
                rect.left() + index as f32 * segment_width + 3.0,
                rect.top() + 3.0,
            ),
            vec2(segment_width - 6.0, rect.height() - 6.0),
        );
        let is_selected = *value == before;
        let is_hovered = hovered == Some(index);
        let segment_radius = CornerRadius::same((radius.nw as f32 - 2.0).max(5.0).round() as u8);

        if is_selected {
            if glass {
                if theme::is_dark() {
                    painter.rect_filled(
                        segment,
                        segment_radius,
                        theme::glass_tinted(90.0, 0.5, theme::accent(), 0.22),
                    );
                    painter.rect_stroke(
                        segment,
                        segment_radius,
                        Stroke::new(1.0_f32, theme::alpha(theme::accent(), 120)),
                        egui::StrokeKind::Inside,
                    );
                } else {
                    painter.rect_filled(
                        segment.translate(vec2(0.0, 1.0)),
                        segment_radius,
                        theme::alpha(Color32::BLACK, 22),
                    );
                    painter.rect_filled(segment, segment_radius, theme::glass_surface(150.0, 1.62));
                }
            } else {
                painter.rect_filled(segment, segment_radius, theme::alpha(theme::accent(), 27));
                painter.rect_stroke(
                    segment,
                    segment_radius,
                    Stroke::new(1.0_f32, theme::alpha(theme::accent(), 150)),
                    egui::StrokeKind::Inside,
                );
            }
        } else if is_hovered {
            painter.rect_filled(
                segment,
                segment_radius,
                if glass {
                    theme::glass_surface(40.0, 0.92)
                } else {
                    theme::alpha(theme::accent(), 12)
                },
            );
        }

        let color = if is_selected {
            theme::accent_ink()
        } else if is_hovered {
            theme::text()
        } else {
            theme::muted()
        };
        let font = theme::sans_medium(11.0);
        let galley = painter.layout_no_wrap(label.clone(), font, color);
        paint_centered(painter, segment.center(), galley, color);
    }

    if let Some(index) = clicked {
        *selected = options[index].0;
    }

    *selected != before
}

/// A wrapping grid of selectable chips. Used where a horizontal segmented
/// control would squeeze long translations into unreadable slivers.
pub fn choice_grid<T: Copy + PartialEq>(
    ui: &mut Ui,
    _id_salt: impl std::hash::Hash,
    selected: &mut T,
    options: &[(T, String)],
) -> bool {
    if options.is_empty() {
        return false;
    }

    let before = *selected;
    let gap = 6.0;
    let columns = options.len().min(3);
    let cell_height = 34.0;
    // Always lay out the full three-column grid. The short last row keeps an
    // empty slot instead of stretching two chips across the whole width, so
    // every chip stays the same size.
    let width = (ui.available_width() - gap * (columns.saturating_sub(1)) as f32) / columns as f32;
    let mut index = 0;

    while index < options.len() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for _ in 0..columns {
                let Some((value, label)) = options.get(index) else {
                    let _ = ui.allocate_exact_size(vec2(width, cell_height), Sense::hover());
                    continue;
                };

                let (rect, response) =
                    ui.allocate_exact_size(vec2(width, cell_height), Sense::click());
                let response = response.on_hover_cursor(CursorIcon::PointingHand);

                let is_selected = *value == before;
                let is_hovered = response.hovered();
                let radius = CornerRadius::same(11);
                let glass = theme::glass();
                let fill = if is_selected {
                    if glass && theme::is_dark() {
                        theme::glass_tinted(90.0, 0.5, theme::accent(), 0.22)
                    } else if glass {
                        theme::glass_surface(150.0, 1.6)
                    } else {
                        theme::alpha(theme::accent(), 34)
                    }
                } else if is_hovered {
                    if glass {
                        theme::glass_surface(42.0, 0.92)
                    } else {
                        theme::alpha(theme::accent(), 12)
                    }
                } else if glass {
                    theme::glass_surface(8.0, 0.98)
                } else {
                    theme::alpha(theme::field(), 180)
                };
                let stroke = if is_selected {
                    Stroke::new(1.0_f32, theme::alpha(theme::accent(), 190))
                } else {
                    Stroke::new(1.0_f32, theme::line_soft())
                };

                let painter = ui.painter();
                painter.rect_filled(rect, radius, fill);
                painter.rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
                let color = if is_selected {
                    theme::accent_ink()
                } else {
                    theme::text()
                };
                let galley = painter.layout_no_wrap(label.clone(), theme::sans_medium(11.0), color);
                paint_centered(painter, rect.center(), galley, color);

                if response.clicked() {
                    *selected = *value;
                }
                index += 1;
            }
        });

        if index < options.len() {
            ui.add_space(gap);
        }
    }

    *selected != before
}

/// A keycap-style label used by the hotkey bindings.
#[cfg_attr(windows, allow(dead_code))]
pub fn keycap(ui: &mut Ui, label: &str, color: Color32) -> Response {
    let size = Vec2::new(ui.available_width().clamp(130.0, 190.0), 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(8),
        if theme::glass() {
            theme::glass_surface(115.0, 1.2)
        } else {
            theme::field()
        },
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, theme::line()),
        egui::StrokeKind::Inside,
    );
    let galley = painter.layout_no_wrap(label.to_owned(), theme::mono_medium(10.5), color);
    paint_centered(painter, rect.center(), galley, color);
    response
}

/// Width of each window control in the custom title bar.
pub const TITLEBAR_BUTTON_WIDTH: f32 = 40.0;
/// Height of the window controls; the title bar center aligns them vertically.
pub const TITLEBAR_BUTTON_HEIGHT: f32 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitlebarIcon {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Window control used by the in-app title bar. Unlike the content icon
/// buttons these have no rounded tile and use a full-button danger hover for
/// Close, matching the familiar desktop chrome.
pub fn titlebar_button(ui: &mut Ui, icon: TitlebarIcon, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(TITLEBAR_BUTTON_WIDTH, TITLEBAR_BUTTON_HEIGHT),
        Sense::click(),
    );
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("titlebar_hover"),
        response.hovered(),
        theme::motion_time(0.12),
    );

    let painter = ui.painter();
    let close = icon == TitlebarIcon::Close;
    if close && hover > 0.001 {
        painter.rect_filled(
            rect,
            CornerRadius::same(7),
            theme::alpha(theme::danger(), (255.0 * hover) as u8),
        );
    } else if hover > 0.001 {
        painter.rect_filled(
            rect,
            CornerRadius::same(7),
            theme::alpha(
                theme::text(),
                (if theme::is_dark() { 26.0 } else { 16.0 } * hover) as u8,
            ),
        );
    }

    let color = if close && hover > 0.5 {
        theme::on_color(theme::danger())
    } else {
        theme::text()
    };
    let center = rect.center();
    let stroke = Stroke::new(1.35_f32, color);
    match icon {
        TitlebarIcon::Minimize => {
            painter.line_segment([center + vec2(-4.5, 2.5), center + vec2(4.5, 2.5)], stroke);
        }
        TitlebarIcon::Maximize => {
            let box_rect = Rect::from_center_size(center, vec2(10.0, 10.0));
            painter.rect_stroke(
                box_rect,
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        TitlebarIcon::Restore => {
            painter.rect_stroke(
                Rect::from_min_max(center + vec2(-4.0, -2.5), center + vec2(4.0, 5.0)),
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [center + vec2(-2.0, -4.5), center + vec2(4.5, -4.5)],
                stroke,
            );
            painter.line_segment([center + vec2(4.5, -4.5), center + vec2(4.5, 2.0)], stroke);
        }
        TitlebarIcon::Close => {
            painter.line_segment([center + vec2(-4.5, -4.5), center + vec2(4.5, 4.5)], stroke);
            painter.line_segment([center + vec2(4.5, -4.5), center + vec2(-4.5, 4.5)], stroke);
        }
    }

    response.on_hover_text(tooltip)
}

/// Size of the compact square action buttons used by the profile block.
pub const ICON_BUTTON_SIZE: f32 = 30.0;

#[derive(Clone, Copy)]
pub enum Icon {
    Save,
    SaveAs,
    Rename,
    Duplicate,
    Export,
    Import,
    Delete,
    Chat,
    Reset,
    Pause,
    Play,
    Settings,
    History,
    Close,
}

/// Small square action button with a painted icon and a tooltip. Used where a
/// text button row would take too much width or height.
pub fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str, danger: bool) -> Response {
    let enabled = ui.is_enabled();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::splat(ICON_BUTTON_SIZE), click_sense(enabled));
    let response = pointer_when_enabled(response, enabled);

    let hovered = enabled && response.hovered();
    let tone = if danger {
        theme::danger()
    } else {
        theme::accent()
    };
    let color = if !enabled {
        theme::dim()
    } else if hovered {
        tone
    } else {
        theme::muted()
    };
    let radius = CornerRadius::same(9);
    let fill = if !enabled {
        theme::alpha(theme::field(), 120)
    } else if hovered {
        theme::alpha(tone, if theme::is_dark() { 22 } else { 14 })
    } else if theme::glass() {
        theme::glass_surface(90.0, 1.1)
    } else {
        theme::alpha(theme::input(), 180)
    };
    let stroke = if hovered {
        Stroke::new(1.0_f32, theme::alpha(tone, 170))
    } else if theme::glass() {
        Stroke::new(
            1.0_f32,
            theme::alpha(Color32::WHITE, if theme::is_dark() { 42 } else { 170 }),
        )
    } else {
        Stroke::new(1.0_f32, theme::line())
    };

    let painter = ui.painter();
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
    paint_icon(painter, icon, rect.shrink(7.0), color);

    response.on_hover_text(tooltip)
}

fn paint_icon(painter: &Painter, icon: Icon, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.4_f32, color);
    let thin = Stroke::new(1.1_f32, color);

    match icon {
        Icon::Save => {
            let body = Rect::from_center_size(rect.center(), vec2(14.0, 14.0));
            paint_floppy(painter, body, stroke, thin);
        }
        Icon::SaveAs => {
            let body = Rect::from_center_size(rect.center() - vec2(1.5, 1.5), vec2(12.0, 12.0));
            paint_floppy(painter, body, stroke, thin);
            let plus = pos2(rect.right() - 1.5, rect.bottom() - 1.5);
            painter.line_segment([plus - vec2(3.0, 0.0), plus + vec2(3.0, 0.0)], stroke);
            painter.line_segment([plus - vec2(0.0, 3.0), plus + vec2(0.0, 3.0)], stroke);
        }
        Icon::Rename => {
            let tip = pos2(rect.left() + 2.0, rect.bottom() - 2.0);
            let cap = pos2(rect.right() - 2.0, rect.top() + 2.0);
            painter.line_segment([tip, cap], stroke);
            painter.line_segment([tip, pos2(tip.x + 4.5, tip.y - 1.0)], thin);
            painter.line_segment([tip, pos2(tip.x + 1.0, tip.y - 4.5)], thin);
            painter.line_segment(
                [
                    pos2(rect.left() + 1.0, rect.bottom() + 1.0),
                    pos2(rect.left() + 6.0, rect.bottom() + 1.0),
                ],
                thin,
            );
        }
        Icon::Duplicate => {
            let back = Rect::from_min_max(
                pos2(rect.left() + 1.0, rect.top() + 1.0),
                pos2(rect.right() - 4.0, rect.bottom() - 4.0),
            );
            let front = Rect::from_min_max(
                pos2(rect.left() + 4.0, rect.top() + 4.0),
                pos2(rect.right() - 1.0, rect.bottom() - 1.0),
            );
            painter.rect_stroke(back, CornerRadius::same(2), thin, egui::StrokeKind::Inside);
            painter.rect_stroke(
                front,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
            let plus = front.center();
            painter.line_segment([plus - vec2(2.5, 0.0), plus + vec2(2.5, 0.0)], thin);
            painter.line_segment([plus - vec2(0.0, 2.5), plus + vec2(0.0, 2.5)], thin);
        }
        Icon::Export | Icon::Import => {
            let tray = Rect::from_min_max(
                pos2(rect.left() + 1.0, rect.center().y + 2.0),
                pos2(rect.right() - 1.0, rect.bottom() - 1.0),
            );
            painter.line_segment(
                [
                    pos2(tray.left(), tray.top()),
                    pos2(tray.left(), tray.bottom()),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(tray.left(), tray.bottom()),
                    pos2(tray.right(), tray.bottom()),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(tray.right(), tray.bottom()),
                    pos2(tray.right(), tray.top()),
                ],
                thin,
            );

            let x = rect.center().x;
            if matches!(icon, Icon::Export) {
                painter.line_segment(
                    [pos2(x, tray.top() - 1.0), pos2(x, rect.top() + 1.0)],
                    stroke,
                );
                painter.line_segment(
                    [pos2(x, rect.top() + 1.0), pos2(x - 3.0, rect.top() + 4.0)],
                    stroke,
                );
                painter.line_segment(
                    [pos2(x, rect.top() + 1.0), pos2(x + 3.0, rect.top() + 4.0)],
                    stroke,
                );
            } else {
                painter.line_segment(
                    [pos2(x, rect.top() + 1.0), pos2(x, tray.bottom() - 2.0)],
                    stroke,
                );
                painter.line_segment(
                    [
                        pos2(x, tray.bottom() - 2.0),
                        pos2(x - 3.0, tray.bottom() - 5.0),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        pos2(x, tray.bottom() - 2.0),
                        pos2(x + 3.0, tray.bottom() - 5.0),
                    ],
                    stroke,
                );
            }
        }
        Icon::Chat => {
            let bubble = Rect::from_min_max(
                pos2(rect.left() + 1.0, rect.top() + 2.0),
                pos2(rect.right() - 1.0, rect.bottom() - 4.0),
            );
            painter.rect_stroke(
                bubble,
                CornerRadius::same(4),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    pos2(bubble.left() + 4.0, bubble.bottom()),
                    pos2(bubble.left() + 3.0, bubble.bottom() + 3.0),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(bubble.left() + 3.0, bubble.bottom() + 3.0),
                    pos2(bubble.left() + 7.0, bubble.bottom()),
                ],
                thin,
            );
            for offset in [-4.0_f32, 0.0, 4.0] {
                painter.circle_filled(
                    pos2(bubble.center().x + offset, bubble.center().y),
                    1.0,
                    color,
                );
            }
        }
        Icon::Reset => {
            let radius = rect.width().min(rect.height()) * 0.36;
            let center = rect.center();
            let left = center.x - radius;
            let right = center.x + radius;
            let top = center.y - radius;
            let bottom = center.y + radius;
            painter.line_segment([pos2(left, top + radius * 0.2), pos2(left, top)], stroke);
            painter.line_segment([pos2(left, top), pos2(left + radius * 0.8, top)], stroke);
            painter.line_segment([pos2(left, top), pos2(left + 1.5, top + 2.5)], stroke);
            painter.line_segment(
                [pos2(left - 0.5, center.y), pos2(left, bottom - 2.0)],
                stroke,
            );
            painter.line_segment(
                [pos2(left, bottom - 2.0), pos2(center.x - 1.0, bottom)],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(center.x - 1.0, bottom),
                    pos2(right - 1.0, bottom - 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [pos2(right - 1.0, bottom - 2.0), pos2(right, center.y)],
                stroke,
            );
            painter.line_segment(
                [pos2(right, center.y), pos2(right - 2.0, top + 2.0)],
                stroke,
            );
        }
        Icon::Delete => {
            let top = rect.top() + 3.0;
            let left = rect.left() + 3.0;
            let right = rect.right() - 3.0;
            let bottom = rect.bottom() - 1.0;
            let center_x = rect.center().x;

            painter.line_segment([pos2(left - 0.5, top), pos2(right + 0.5, top)], stroke);
            painter.line_segment(
                [pos2(center_x - 2.0, top - 2.0), pos2(center_x - 2.0, top)],
                thin,
            );
            painter.line_segment(
                [
                    pos2(center_x - 2.0, top - 2.0),
                    pos2(center_x + 2.0, top - 2.0),
                ],
                thin,
            );
            painter.line_segment(
                [pos2(center_x + 2.0, top - 2.0), pos2(center_x + 2.0, top)],
                thin,
            );
            painter.line_segment([pos2(left, top + 1.0), pos2(left + 1.0, bottom)], stroke);
            painter.line_segment([pos2(right, top + 1.0), pos2(right - 1.0, bottom)], stroke);
            painter.line_segment(
                [pos2(left + 1.0, bottom), pos2(right - 1.0, bottom)],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(center_x - 2.0, top + 3.0),
                    pos2(center_x - 2.0, bottom - 2.0),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(center_x + 2.0, top + 3.0),
                    pos2(center_x + 2.0, bottom - 2.0),
                ],
                thin,
            );
        }
        Icon::Settings => {
            let center = rect.center();
            painter.circle_stroke(center, 4.4, stroke);
            painter.circle_filled(center, 1.7, color);
            for step in 0..8 {
                let angle = step as f32 * std::f32::consts::FRAC_PI_4;
                let dir = vec2(angle.cos(), angle.sin());
                painter.line_segment(
                    [center + dir * 5.4, center + dir * 7.4],
                    Stroke::new(1.8_f32, color),
                );
            }
        }
        Icon::History => {
            let center = rect.center();
            let radius = rect.width().min(rect.height()) * 0.38;
            painter.circle_stroke(center, radius, stroke);
            painter.line_segment([center, center + vec2(0.0, -radius * 0.55)], thin);
            painter.line_segment([center, center + vec2(radius * 0.42, radius * 0.25)], thin);
        }
        Icon::Close => {
            let inset = rect.shrink(1.5);
            painter.line_segment([inset.left_top(), inset.right_bottom()], stroke);
            painter.line_segment([inset.right_top(), inset.left_bottom()], stroke);
        }
        Icon::Pause => {
            let bar = Stroke::new(2.4_f32, color);
            let offset = rect.width() * 0.22;
            for dx in [-offset, offset] {
                let x = rect.center().x + dx;
                painter.line_segment(
                    [pos2(x, rect.top() + 2.0), pos2(x, rect.bottom() - 2.0)],
                    bar,
                );
            }
        }
        Icon::Play => {
            let points = vec![
                pos2(rect.left() + 3.0, rect.top() + 2.0),
                pos2(rect.right() - 2.0, rect.center().y),
                pos2(rect.left() + 3.0, rect.bottom() - 2.0),
            ];
            painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
        }
    }
}

fn paint_floppy(painter: &Painter, body: Rect, stroke: Stroke, thin: Stroke) {
    painter.rect_stroke(
        body,
        CornerRadius::same(2),
        stroke,
        egui::StrokeKind::Inside,
    );
    painter.rect_filled(
        Rect::from_min_size(pos2(body.left() + 4.0, body.top() + 1.0), vec2(6.0, 4.0)),
        CornerRadius::same(1),
        stroke.color,
    );
    painter.rect_stroke(
        Rect::from_min_size(pos2(body.left() + 3.0, body.bottom() - 5.0), vec2(8.0, 4.0)),
        CornerRadius::same(1),
        thin,
        egui::StrokeKind::Inside,
    );
}

pub fn parameter_slider(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), ROW_HEIGHT),
        Sense::click_and_drag(),
    );
    let mut response = response.on_hover_cursor(CursorIcon::ResizeHorizontal);

    let before = *value;
    if response.dragged() || response.clicked() {
        if let Some(position) = response.interact_pointer_pos() {
            let left = rect.left() + 9.0;
            let right = rect.right() - 9.0;
            let t = ((position.x - left) / (right - left).max(1.0)).clamp(0.0, 1.0);
            let mut next = from_norm(t, &range);
            if step > 0.0 {
                next = (next / step).round() * step;
            }
            *value = next.clamp(*range.start(), *range.end());
        }
    }

    if (*value - before).abs() > f64::EPSILON {
        response.mark_changed();
    }

    let t = to_norm(*value, &range);
    let left = rect.left() + 9.0;
    let right = rect.right() - 9.0;
    let center_y = rect.center().y;
    let handle_x = left + t * (right - left);

    let hot = response.hovered() || response.dragged();
    let painter = ui.painter();
    if hot {
        painter.circle_filled(
            pos2(handle_x, center_y),
            15.0,
            theme::alpha(theme::accent(), 22),
        );
    }

    let track = Rect::from_min_max(pos2(left, center_y - 3.5), pos2(right, center_y + 3.5));
    painter.rect_filled(track, CornerRadius::same(3), theme::line_soft());

    if handle_x > left + 0.5 {
        let fill = Rect::from_min_max(pos2(left, center_y - 3.5), pos2(handle_x, center_y + 3.5));
        painter.rect_filled(fill, CornerRadius::same(3), theme::accent());
    }

    let handle = pos2(handle_x, center_y);
    let radius = if hot { 8.5 } else { 8.0 };
    // Soft contact shadow, a light face and an accent ring. This reads as a
    // real control on both light and dark themes instead of a flat dot.
    painter.circle_filled(
        handle + vec2(0.0, 1.5),
        radius + 1.0,
        theme::alpha(Color32::BLACK, if theme::is_dark() { 60 } else { 28 }),
    );
    painter.circle_filled(
        handle,
        radius,
        if theme::is_dark() {
            Color32::from_rgb(244, 246, 249)
        } else {
            Color32::WHITE
        },
    );
    painter.circle_stroke(handle, radius, Stroke::new(2.2_f32, theme::accent()));

    response
}

fn paint_field_fill(ui: &Ui, rect: Rect) {
    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), theme::field());
}

fn paint_field_border(ui: &Ui, rect: Rect, hovered: bool, focused: bool) {
    let (color, width) = if focused {
        (theme::accent(), 1.6)
    } else if hovered {
        (theme::alpha(theme::accent(), 150), 1.2)
    } else {
        (theme::line_soft(), 1.0_f32)
    };
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(width, color),
        egui::StrokeKind::Inside,
    );
}

/// Total width of a parameter field plus its stacked step buttons, so the
/// slider row can reserve enough space without clipping the group. The width
/// is fixed per style, which is what makes all slider tracks and fields line
/// up.
pub fn numeric_row_width() -> f32 {
    STANDARD_FIELD.width()
}

/// Width of the compact field used by the Simple layout.
pub fn compact_numeric_row_width() -> f32 {
    COMPACT_FIELD.width()
}

fn configure_field_child(ui: &mut Ui, rect: Rect, value_width: f32) -> Ui {
    // Center the widget inside the field box. A right-to-left layout used to
    // push the DragValue against the right edge, which left the number visibly
    // off-centre (the box is a few pixels wider than the interactive area).
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
    );
    child.style_mut().override_text_style = Some(TextStyle::Monospace);
    child.style_mut().override_font_id = Some(theme::mono_medium(12.0));
    child.spacing_mut().interact_size =
        Vec2::new(value_width - 2.0 * FIELD_PADDING, FIELD_HEIGHT - 2.0);
    child.spacing_mut().button_padding = Vec2::new(FIELD_PADDING, 1.0);
    // The field paints its own fill and border. Keep DragValue's text-edit
    // mode from drawing a second frame (its own background and focus stroke)
    // on top of ours, which otherwise looks like an input inside an input.
    child.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
    // text-edit mode uses `selection.stroke.color` for the selected glyphs,
    // so a fully transparent stroke made the number vanish while selecting.
    // Keep the normal text colour but zero width: the glyphs stay readable and
    // the stroke paints nothing around the focus frame.
    let text_color = child.visuals().text_color();
    child.visuals_mut().selection.stroke = Stroke::new(0.0_f32, text_color);
    child.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    child.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
    child.visuals_mut().widgets.hovered.weak_bg_fill = Color32::TRANSPARENT;
    child.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE;
    child.visuals_mut().widgets.active.weak_bg_fill = theme::alpha(theme::accent(), 14);
    child.visuals_mut().widgets.active.bg_stroke = Stroke::NONE;
    child
}

/// Allocates the whole field group and returns its outer rect together with
/// the rect that holds only the value box.
fn allocate_field(ui: &mut Ui, metrics: FieldMetrics) -> (Rect, Rect) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(metrics.width(), FIELD_HEIGHT), Sense::hover());
    let value_rect = Rect::from_min_size(rect.min, Vec2::new(metrics.value, rect.height()));
    (rect, value_rect)
}

/// Draws the bordered value box and adds the inner widget.
fn add_value_box(ui: &mut Ui, value_rect: Rect, value: impl egui::widgets::Widget) -> Response {
    paint_field_fill(ui, value_rect);
    let mut child = configure_field_child(ui, value_rect, value_rect.width());
    let response = child.add_sized(
        Vec2::new(value_rect.width() - 2.0 * FIELD_PADDING, FIELD_HEIGHT - 2.0),
        value,
    );

    // Paint the border last so it stays crisp over the field content, and give
    // idle fields a visible outline instead of blending into the panel.
    let hovered = response.hovered() || ui.rect_contains_pointer(value_rect);
    paint_field_border(ui, value_rect, hovered, response.has_focus());
    response
}

fn paint_suffix(ui: &Ui, group: Rect, suffix: &str) {
    let galley =
        ui.painter()
            .layout_no_wrap(suffix.to_owned(), theme::mono_medium(9.0), theme::dim());
    ui.painter().galley(
        pos2(
            group.right() - galley.size().x,
            group.center().y - galley.size().y * 0.5,
        ),
        galley,
        theme::dim(),
    );
}

/// One half of the stacked step control. The plus sits on top, the minus
/// below, mirroring the direction of the value.
fn step_button(ui: &mut Ui, rect: Rect, plus: bool, enabled: bool) -> Response {
    // Coordinates make the id unique per row without threading a name through
    // every caller.
    let id = egui::Id::new((
        "field_step",
        plus,
        rect.left().to_bits(),
        rect.top().to_bits(),
    ));
    let response = pointer_when_enabled(ui.interact(rect, id, click_sense(enabled)), enabled);

    let hovered = enabled && response.hovered();
    let fill = if hovered {
        theme::alpha(theme::accent(), 24)
    } else {
        theme::field()
    };
    let stroke = if hovered {
        theme::alpha(theme::accent(), 150)
    } else {
        theme::line_soft()
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(7), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, stroke),
        egui::StrokeKind::Inside,
    );

    let color = if !enabled {
        theme::dim()
    } else if hovered {
        theme::accent()
    } else {
        theme::muted()
    };
    let center = rect.center();
    let half = 4.0;
    let stroke = Stroke::new(1.4_f32, color);
    painter.line_segment(
        [
            pos2(center.x - half, center.y),
            pos2(center.x + half, center.y),
        ],
        stroke,
    );
    if plus {
        painter.line_segment(
            [
                pos2(center.x, center.y - half),
                pos2(center.x, center.y + half),
            ],
            stroke,
        );
    }
    response
}

/// Draws the stacked `+`/`-` buttons and reports `-1`, `0` or `1`.
fn step_column(ui: &mut Ui, rect: Rect, can_decrease: bool, can_increase: bool) -> i32 {
    let button_height = (rect.height() - STEP_GAP) * 0.5;
    let plus_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), button_height));
    let minus_rect = Rect::from_min_size(
        pos2(rect.left(), plus_rect.bottom() + STEP_GAP),
        Vec2::new(rect.width(), button_height),
    );

    let mut delta = 0;
    if step_button(ui, minus_rect, false, can_decrease).clicked() {
        delta -= 1;
    }
    if step_button(ui, plus_rect, true, can_increase).clicked() {
        delta += 1;
    }
    delta
}

fn field_slider_position(value_rect: Rect, metrics: FieldMetrics) -> Rect {
    Rect::from_min_size(
        pos2(value_rect.right() + metrics.gap, value_rect.top()),
        Vec2::new(metrics.steps, value_rect.height()),
    )
}

fn f64_field(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
    decimals: usize,
    step: f64,
    metrics: FieldMetrics,
) -> bool {
    let before = *value;
    let (_, value_rect) = allocate_field(ui, metrics);
    let response = add_value_box(
        ui,
        value_rect,
        egui::DragValue::new(value)
            .range(range.clone())
            .speed(speed)
            .max_decimals(decimals),
    );

    if metrics.steps > 0.0 {
        let can_decrease = *value > *range.start();
        let can_increase = *value < *range.end();
        let delta = step_column(
            ui,
            field_slider_position(value_rect, metrics),
            can_decrease,
            can_increase,
        );
        if delta != 0 {
            let next = *value + delta as f64 * step;
            *value = next.clamp(*range.start(), *range.end());
        }
    }

    response.changed() || (*value - before).abs() > f64::EPSILON
}

pub fn numeric_field(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
    decimals: usize,
    step: f64,
) -> bool {
    f64_field(ui, value, range, speed, decimals, step, STANDARD_FIELD)
}

/// Same numeric field as [`numeric_field`], narrowed for the Simple layout.
pub fn numeric_field_compact(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
    decimals: usize,
    step: f64,
) -> bool {
    f64_field(ui, value, range, speed, decimals, step, COMPACT_FIELD)
}

/// Single-line text input that follows the same field styling as the numeric
/// controls. Used by the profile dialogs for names and file paths.
pub fn text_field(ui: &mut Ui, text: &mut String, hint: &str) -> Response {
    let height = 34.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), theme::field());
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0_f32, theme::line()),
        egui::StrokeKind::Inside,
    );

    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(egui::vec2(10.0, 4.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.style_mut().override_font_id = Some(theme::sans(13.0));
    let response = child.add(
        egui::TextEdit::singleline(text)
            .frame(egui::Frame::NONE)
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .text_color(theme::text()),
    );

    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0_f32, theme::accent()),
            egui::StrokeKind::Inside,
        );
    }
    response
}

pub fn integer_field(
    ui: &mut Ui,
    value: &mut u64,
    range: std::ops::RangeInclusive<u64>,
    speed: f64,
    step: u64,
) -> bool {
    let before = *value;
    let (_, value_rect) = allocate_field(ui, STANDARD_FIELD);
    let response = add_value_box(
        ui,
        value_rect,
        egui::DragValue::new(value)
            .range(range.clone())
            .speed(speed)
            .max_decimals(0),
    );

    let can_decrease = *value > *range.start();
    let can_increase = *value < *range.end();
    let delta = step_column(
        ui,
        field_slider_position(value_rect, STANDARD_FIELD),
        can_decrease,
        can_increase,
    );
    if delta != 0 {
        let step = step as i64;
        let next = (*value as i64).saturating_add(delta as i64 * step);
        *value = next.clamp(*range.start() as i64, *range.end() as i64) as u64;
    }

    response.changed() || *value != before
}

/// Signed whole-number field used by the fixed-point coordinates.
pub fn coordinate_field(ui: &mut Ui, value: &mut i32, suffix: &str) -> bool {
    let (rect, value_rect) = allocate_field(ui, COORDINATE_FIELD);
    let response = add_value_box(
        ui,
        value_rect,
        egui::DragValue::new(value).speed(1.0).max_decimals(0),
    );
    paint_suffix(ui, rect, suffix);
    response.changed()
}

pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> Response {
    let box_size = 18.0;
    let gap = 8.0;
    let font = theme::sans(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme::text());
    let height = FIELD_HEIGHT.max(galley.size().y + 4.0);
    let size = Vec2::new(box_size + gap + galley.size().x, height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    let mut response = pointer_when_enabled(response, enabled);

    let mut changed = enabled && response.clicked();
    if enabled && response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Space)) {
        changed = true;
    }
    if changed {
        *checked = !*checked;
    }

    let hovered = enabled && response.hovered();
    let box_rect = Rect::from_min_size(
        pos2(rect.left(), rect.center().y - box_size * 0.5),
        Vec2::splat(box_size),
    );
    let painter = ui.painter();
    let fill = if *checked {
        theme::accent()
    } else if hovered {
        theme::alpha(theme::accent(), 18)
    } else if theme::glass() {
        theme::glass_surface(150.0, 1.1)
    } else {
        theme::input()
    };
    let stroke = if *checked || hovered {
        theme::accent()
    } else if theme::glass() {
        theme::line()
    } else {
        theme::muted()
    };
    let box_radius = CornerRadius::same(if theme::glass() { 6 } else { 5 });
    painter.rect_filled(box_rect, box_radius, fill);
    painter.rect_stroke(
        box_rect,
        box_radius,
        Stroke::new(1.5_f32, stroke),
        egui::StrokeKind::Inside,
    );

    if *checked {
        let check = Stroke::new(2.0_f32, theme::on_accent());
        painter.line_segment(
            [
                pos2(box_rect.left() + 3.8, box_rect.center().y),
                pos2(box_rect.left() + 6.8, box_rect.bottom() - 4.3),
            ],
            check,
        );
        painter.line_segment(
            [
                pos2(box_rect.left() + 6.8, box_rect.bottom() - 4.3),
                pos2(box_rect.right() - 3.5, box_rect.top() + 4.5),
            ],
            check,
        );
    }

    let color = if enabled { theme::text() } else { theme::dim() };
    let galley = painter.layout_no_wrap(label.to_owned(), font, color);
    painter.galley(
        pos2(
            box_rect.right() + gap,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );

    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, *checked, label));

    if changed {
        response.mark_changed();
    }
    response
}

pub fn pipette_button(ui: &mut Ui, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let accent = theme::accent();
    let color = if active {
        accent
    } else if response.hovered() {
        theme::text()
    } else {
        theme::muted()
    };

    if active || response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            theme::alpha(accent, if active { 24 } else { 10 }),
        );
    }

    // A small eyedropper: round bulb at the top right, diagonal stem and a
    // wider tip at the bottom left.
    let center = rect.center();
    let painter = ui.painter();
    let bulb = pos2(center.x + 4.0, center.y - 4.0);
    painter.circle_filled(bulb, 3.0, color);
    painter.line_segment(
        [
            pos2(center.x + 2.0, center.y - 2.0),
            pos2(center.x - 5.0, center.y + 5.0),
        ],
        Stroke::new(1.8_f32, color),
    );
    painter.line_segment(
        [
            pos2(center.x - 5.0, center.y + 5.0),
            pos2(center.x - 7.0, center.y + 7.0),
        ],
        Stroke::new(2.8_f32, color),
    );

    response
}

pub fn text_button(ui: &mut Ui, label: &str, idle: Color32, hover: Color32) -> Response {
    let label = i18n::title_case(label);
    let enabled = ui.is_enabled();
    let idle = if enabled { idle } else { theme::dim() };
    let prepared = ui
        .painter()
        .layout_no_wrap(label.clone(), theme::sans_medium(11.0), idle);
    let size = Vec2::new(prepared.size().x + 24.0, 30.0);
    let (rect, response) = ui.allocate_exact_size(size, click_sense(enabled));
    let response = pointer_when_enabled(response, enabled);

    let color = if enabled && response.hovered() {
        hover
    } else {
        idle
    };
    let painter = ui.painter();
    let glass = theme::glass();
    let radius = CornerRadius::same(if glass { 12 } else { 8 });
    if enabled {
        let (fill, stroke) = if glass {
            if response.hovered() {
                (
                    theme::alpha(hover, 34),
                    Stroke::new(1.0_f32, theme::alpha(hover, 170)),
                )
            } else {
                (
                    theme::glass_surface(85.0, 1.45),
                    Stroke::new(1.0_f32, theme::line()),
                )
            }
        } else if response.hovered() {
            (
                theme::alpha(hover, 16),
                Stroke::new(1.0_f32, theme::alpha(hover, 190)),
            )
        } else {
            (
                theme::alpha(theme::input(), 210),
                Stroke::new(1.0_f32, theme::line()),
            )
        };
        painter.rect_filled(rect, radius, fill);
        painter.rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
    }
    let galley = painter.layout_no_wrap(label, theme::sans_medium(11.0), color);
    paint_centered(painter, rect.center(), galley, color);

    response
}

pub fn solid_button(ui: &mut Ui, label: &str, fill: Color32, text: Color32) -> Response {
    let button = egui::Button::new(
        RichText::new(i18n::title_case(label))
            .font(theme::sans_medium(12.0))
            .color(text),
    )
    .fill(fill)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(10))
    .min_size(Vec2::new(0.0, 38.0));
    ui.add(button)
}

fn arc(painter: &Painter, center: Pos2, radius: f32, start: f32, end: f32, stroke: Stroke) {
    const STEPS: usize = 48;
    let points = (0..=STEPS)
        .map(|index| {
            let t = index as f32 / STEPS as f32;
            let angle = start + (end - start) * t;
            center + vec2(angle.cos(), angle.sin()) * radius
        })
        .collect();
    painter.add(Shape::line(points, stroke));
}

fn to_norm(value: f64, range: &std::ops::RangeInclusive<f64>) -> f32 {
    let start = *range.start();
    let end = *range.end();
    if end <= start {
        return 0.0;
    }
    let value = value.clamp(start, end);
    ((value - start) / (end - start)).clamp(0.0, 1.0) as f32
}

fn from_norm(t: f32, range: &std::ops::RangeInclusive<f64>) -> f64 {
    let start = *range.start();
    let end = *range.end();
    let t = t.clamp(0.0, 1.0) as f64;
    start + (end - start) * t
}

#[cfg(test)]
mod tests {
    use super::{from_norm, to_norm};

    fn assert_linear(range: std::ops::RangeInclusive<f64>, samples: &[f64]) {
        let start = *range.start();
        let end = *range.end();
        let tolerance = (end - start) * 1e-6 + 1e-6;
        for &value in samples {
            let expected = ((value - start) / (end - start)) as f32;
            let t = to_norm(value, &range);
            assert!(
                (t - expected).abs() < 1e-6,
                "{value} in {start}..={end} maps to {t}, expected {expected}"
            );
            assert!((from_norm(t, &range) - value).abs() < tolerance);
        }
    }

    #[test]
    fn every_parameter_slider_maps_linearly() {
        // Speed, hold, random interval, jitter, delay, sequence interval,
        // spread and the percent sliders all share the same linear mapping.
        assert_linear(1.0..=1000.0, &[1.0, 50.0, 500.0, 1000.0]);
        assert_linear(1.0..=5000.0, &[1.0, 100.0, 2500.0, 5000.0]);
        assert_linear(10.0..=60000.0, &[10.0, 1000.0, 30000.0, 60000.0]);
        assert_linear(0.0..=100.0, &[0.0, 25.0, 50.0, 100.0]);
        assert_linear(0.0..=10000.0, &[0.0, 1000.0, 5000.0, 10000.0]);
        assert_linear(1.0..=60000.0, &[1.0, 100.0, 30000.0, 60000.0]);
        assert_linear(0.0..=500.0, &[0.0, 125.0, 250.0, 500.0]);
        assert_linear(10.0..=100.0, &[10.0, 25.0, 55.0, 100.0]);
        assert_linear(0.0..=80.0, &[0.0, 20.0, 40.0, 80.0]);
    }
}
