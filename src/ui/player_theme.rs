//! Hand-painted player-area visuals for the four themed player styles.
//!
//! Everything here is drawn with GPUI quads and paths so the player area does
//! not depend on external assets. The module is shared by the main player
//! (`PlayerArea`) and the floating mini player, which keeps the two surfaces
//! visually consistent.

use gpui_kit::{
    BorderStyle, Bounds, Corners, Edges, Hsla, PathBuilder, Pixels, Rgba, Window, point, px, quad,
    size,
};

use crate::services::config::{PlayerAccent, PlayerTheme};

/// Fallback height of the themed player area. The live height comes from
/// `ClientConfig::player_height` so the bar can be resized.
pub const STAGE_HEIGHT: f32 = crate::services::config::DEFAULT_PLAYER_HEIGHT;

/// Height of the custom progress canvas in the themed player.
pub const PROGRESS_HEIGHT: f32 = 26.;

/// Shared left/right column widths so the progress and transport controls line
/// up in every player style.
pub const PLAYER_LEFT_WIDTH: f32 = 260.;
pub const PLAYER_RIGHT_WIDTH: f32 = 200.;
pub const PLAYER_CONTENT_GAP: f32 = 16.;
pub const PLAYER_EDGE_PADDING: f32 = 18.;

/// Top offset of the progress/transport stack. The stack is centred, then
/// nudged down by this amount; 6px lower than a plain centre per the design.
pub const PLAYER_CONTENT_NUDGE: f32 = 6.0;

/// Height of the progress + transport stack (26px progress + 2px gap + 38px
/// play button). Used to position the stack when the bar is resized.
pub fn player_content_top(height: f32) -> f32 {
    let centred = (height - 66.0) * 0.5 + PLAYER_CONTENT_NUDGE;
    // Keep the stack inside the painted inner frame (10px bottom inset) when
    // the bar is dragged down to its minimum.
    centred.clamp(0.0, (height - 76.0).max(0.0))
}

/// Logical mini-player size. Mirrors `mini_player::MINI_HEIGHT`.
pub const MINI_HEIGHT: f32 = 112.;

#[derive(Clone, Copy)]
pub struct Style {
    pub title: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub accent: Rgba,
    pub accent2: Rgba,
    pub border: Rgba,
    pub panel: Rgba,
    pub control: Rgba,
    pub control_text: Rgba,
    pub light: bool,
}

pub fn style(theme: PlayerTheme) -> Style {
    match theme {
        PlayerTheme::Ink => Style {
            title: rgb(0x241f17),
            text: rgb(0x3a3125),
            muted: rgb(0x7c6a50),
            accent: rgb(0xa53326),
            accent2: rgb(0xa97e3f),
            border: Rgba {
                r: 0.41,
                g: 0.31,
                b: 0.18,
                a: 0.28,
            },
            panel: Rgba {
                r: 0.98,
                g: 0.95,
                b: 0.88,
                a: 0.45,
            },
            control: Rgba {
                r: 0.96,
                g: 0.92,
                b: 0.83,
                a: 0.55,
            },
            control_text: rgb(0x5c4d35),
            light: true,
        },
        PlayerTheme::Cyber => Style {
            title: rgb(0xeffeff),
            text: rgb(0xd7f8ff),
            muted: rgb(0x86f6ff),
            accent: rgb(0x24f0ff),
            accent2: rgb(0xff2bd6),
            border: Rgba {
                r: 0.14,
                g: 0.94,
                b: 1.0,
                a: 0.28,
            },
            panel: Rgba {
                r: 0.04,
                g: 0.07,
                b: 0.14,
                a: 0.55,
            },
            control: Rgba {
                r: 0.14,
                g: 0.94,
                b: 1.0,
                a: 0.07,
            },
            control_text: rgb(0x86f6ff),
            light: false,
        },
        PlayerTheme::Dj => Style {
            title: rgb(0xfff8ee),
            text: rgb(0xf6efe6),
            muted: rgb(0xffc48a),
            accent: rgb(0xff8a1f),
            accent2: rgb(0xa24bff),
            border: Rgba {
                r: 1.0,
                g: 0.54,
                b: 0.12,
                a: 0.22,
            },
            panel: Rgba {
                r: 0.09,
                g: 0.07,
                b: 0.11,
                a: 0.55,
            },
            control: Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.06,
            },
            control_text: rgb(0xffe9d2),
            light: false,
        },
        PlayerTheme::Vapor => Style {
            title: rgb(0xfff8ef),
            text: rgb(0xfff0f7),
            muted: rgb(0xffd6ec),
            accent: rgb(0xff7ad9),
            accent2: rgb(0x66e0ff),
            border: Rgba {
                r: 1.0,
                g: 0.69,
                b: 0.84,
                a: 0.3,
            },
            panel: Rgba {
                r: 0.13,
                g: 0.06,
                b: 0.21,
                a: 0.4,
            },
            control: Rgba {
                r: 1.0,
                g: 0.96,
                b: 0.9,
                a: 0.9,
            },
            control_text: rgb(0x2b1839),
            light: false,
        },
        PlayerTheme::Classic => Style {
            title: rgb(0xffffff),
            text: rgb(0xffffff),
            muted: rgb(0xaaaaaa),
            accent: rgb(0x4a90d9),
            accent2: rgb(0x4a90d9),
            border: Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.15,
            },
            panel: Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.2,
            },
            control: Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.08,
            },
            control_text: rgb(0xffffff),
            light: false,
        },
    }
}

/// Configurable appearance shared by the main player and the floating mini
/// player: a base theme, an optional decorative background and an optional
/// accent override.
#[derive(Clone, Copy, Debug)]
pub struct Skin {
    pub theme: PlayerTheme,
    pub background: bool,
    pub accent: Option<Rgba>,
}

impl Skin {
    pub fn new(theme: PlayerTheme, background: bool, accent: PlayerAccent) -> Self {
        Self {
            theme,
            background,
            accent: accent.rgb().map(rgb),
        }
    }

    pub fn style(&self) -> Style {
        let mut style = style(self.theme);
        if let Some(accent) = self.accent {
            style.accent = accent;
            style.accent2 = lighten(accent, 0.38);
            style.border = with_alpha(accent, 0.35);
        }
        style
    }

    pub fn accent_pair(&self) -> Option<(Rgba, Rgba)> {
        let accent = self.accent?;
        Some((accent, lighten(accent, 0.30)))
    }
}

fn lighten(color: Rgba, amount: f32) -> Rgba {
    let amount = amount.clamp(0., 1.);
    Rgba {
        r: color.r + (1. - color.r) * amount,
        g: color.g + (1. - color.g) * amount,
        b: color.b + (1. - color.b) * amount,
        a: color.a,
    }
}

pub fn font_family(theme: PlayerTheme) -> &'static str {
    match theme {
        PlayerTheme::Ink | PlayerTheme::Vapor => "Noto Serif CJK SC",
        _ => "Noto Sans CJK SC",
    }
}

pub fn mono_family() -> &'static str {
    "Noto Sans Mono CJK SC"
}

/// Parses a six-digit `0xRRGGBB` literal. `gpui_kit::rgba` expects
/// `0xRRGGBBAA`, so append a fully opaque alpha byte.
pub fn rgb(hex: u32) -> Rgba {
    gpui_kit::rgba((hex << 8) | 0xff)
}

pub fn with_alpha(color: Rgba, alpha: f32) -> Rgba {
    Rgba {
        a: color.a * alpha.clamp(0., 1.),
        ..color
    }
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0., 1.);
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

fn clamp01(value: f32) -> f32 {
    value.clamp(0., 1.)
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t.clamp(0., 1.)
}

fn beat_pulse(time: f32) -> f32 {
    (0.5 + 0.5 * (time * 11.2).sin()).powf(8.)
}

fn spectrum(index: usize, time: f32) -> f32 {
    let i = index as f32;
    let value = 0.52 * (time * 2.05 + i * 0.47 + (i * 0.17).sin() * 1.9).sin()
        + 0.30 * (time * 4.11 - i * 0.23).sin()
        + 0.16 * (time * 6.83 + i * 0.91).sin()
        + 0.10 * (time * 10.7 - i * 0.57).sin();
    clamp01(0.42 + 0.58 * value)
}

/// A stable pseudo-level used by the little VU meters next to the stage.
pub fn level(index: usize, time: f32, playing: bool) -> f32 {
    let value = spectrum(index, time);
    if playing {
        (0.16 + value * 0.80).clamp(0., 1.)
    } else {
        0.06 + value * 0.08
    }
}

// ---------------------------------------------------------------------------
// Low-level painting
// ---------------------------------------------------------------------------

fn fill_rect(window: &mut Window, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Rgba) {
    if w <= 0. || h <= 0. || color.a <= 0.001 {
        return;
    }
    window.paint_quad(quad(
        Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
        Corners::all(px(radius.max(0.))),
        Hsla::from(color),
        Edges::all(px(0.)),
        Hsla::from(Rgba::default()),
        BorderStyle::default(),
    ));
}

#[allow(clippy::too_many_arguments)]
fn stroke_rect(
    window: &mut Window,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    width: f32,
    color: Rgba,
) {
    if w <= 0. || h <= 0. || color.a <= 0.001 {
        return;
    }
    window.paint_quad(quad(
        Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
        Corners::all(px(radius.max(0.))),
        Hsla::from(Rgba::default()),
        Edges::all(px(width)),
        Hsla::from(color),
        BorderStyle::default(),
    ));
}

fn fill_circle(window: &mut Window, cx: f32, cy: f32, radius: f32, color: Rgba) {
    fill_rect(
        window,
        cx - radius,
        cy - radius,
        radius * 2.,
        radius * 2.,
        radius,
        color,
    );
}

fn stroke_circle(window: &mut Window, cx: f32, cy: f32, radius: f32, width: f32, color: Rgba) {
    if radius <= 0. || color.a <= 0.001 {
        return;
    }
    let segments = ((radius * 2.2) as usize).clamp(18, 64);
    let mut builder = PathBuilder::stroke(px(width));
    for index in 0..=segments {
        let angle = index as f32 / segments as f32 * std::f32::consts::TAU;
        let x = cx + radius * angle.cos();
        let y = cy + radius * angle.sin();
        if index == 0 {
            builder.move_to(point(px(x), px(y)));
        } else {
            builder.line_to(point(px(x), px(y)));
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, Hsla::from(color));
    }
}

fn fill_polygon(window: &mut Window, points: &[(f32, f32)], color: Rgba) {
    if points.len() < 3 || color.a <= 0.001 {
        return;
    }
    let mut builder = PathBuilder::fill();
    builder.move_to(point(px(points[0].0), px(points[0].1)));
    for (x, y) in &points[1..] {
        builder.line_to(point(px(*x), px(*y)));
    }
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, Hsla::from(color));
    }
}

fn stroke_line(window: &mut Window, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Rgba) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let length = (dx * dx + dy * dy).sqrt();
    if length <= 0.01 || color.a <= 0.001 {
        return;
    }
    let nx = -dy / length * width * 0.5;
    let ny = dx / length * width * 0.5;
    fill_polygon(
        window,
        &[
            (x1 + nx, y1 + ny),
            (x2 + nx, y2 + ny),
            (x2 - nx, y2 - ny),
            (x1 - nx, y1 - ny),
        ],
        color,
    );
}

fn gradient_bands(
    window: &mut Window,
    width: f32,
    height: f32,
    origin_x: f32,
    origin_y: f32,
    stops: &[(f32, Rgba)],
    steps: usize,
) {
    for step in 0..steps {
        let t = step as f32 / (steps - 1).max(1) as f32;
        let color = sample_stops(stops, t);
        fill_rect(
            window,
            origin_x,
            origin_y + height * step as f32 / steps as f32,
            width,
            height / steps as f32 + 1.,
            0.,
            color,
        );
    }
}

fn sample_stops(stops: &[(f32, Rgba)], t: f32) -> Rgba {
    let mut previous = stops[0];
    for stop in &stops[1..] {
        if t <= stop.0 {
            let span = (stop.0 - previous.0).max(0.0001);
            return mix(previous.1, stop.1, (t - previous.0) / span);
        }
        previous = *stop;
    }
    previous.1
}

fn glow(window: &mut Window, cx: f32, cy: f32, radius: f32, color: Rgba, layers: usize) {
    for layer in (0..layers).rev() {
        let k = (layer + 1) as f32 / layers as f32;
        fill_circle(window, cx, cy, radius * k, with_alpha(color, 0.035));
    }
}

// ---------------------------------------------------------------------------
// Full player area backgrounds
// ---------------------------------------------------------------------------

pub fn paint_stage(
    theme: PlayerTheme,
    window: &mut Window,
    bounds: Bounds<Pixels>,
    time: f32,
    playing: bool,
) {
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    if width < 8. || height < 8. {
        return;
    }
    let x = bounds.origin.x.as_f32();
    let y = bounds.origin.y.as_f32();
    match theme {
        PlayerTheme::Ink => paint_ink_stage(window, x, y, width, height, time, playing),
        PlayerTheme::Cyber => paint_cyber_stage(window, x, y, width, height, time, playing),
        PlayerTheme::Dj => paint_dj_stage(window, x, y, width, height, time, playing),
        PlayerTheme::Vapor => paint_vapor_stage(window, x, y, width, height, time, playing),
        PlayerTheme::Classic => {}
    }
}

/// Paints the configurable player stage: either the full themed artwork or a
/// plain gradient, followed by an optional accent wash.
pub fn paint_player_stage(
    skin: Skin,
    window: &mut Window,
    bounds: Bounds<Pixels>,
    time: f32,
    playing: bool,
) {
    if matches!(skin.theme, PlayerTheme::Classic) {
        return;
    }
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    if width < 8. || height < 8. {
        return;
    }
    let ox = bounds.origin.x.as_f32();
    let oy = bounds.origin.y.as_f32();
    if skin.background {
        paint_stage(skin.theme, window, bounds, time, playing);
    } else {
        paint_plain_stage(skin.theme, window, ox, oy, width, height);
    }
    if let Some((accent, secondary)) = skin.accent_pair() {
        paint_accent_wash(
            window,
            ox,
            oy,
            width,
            height,
            accent,
            secondary,
            skin.background,
            style(skin.theme).light,
            1.0,
        );
    }
}

fn paint_plain_stage(theme: PlayerTheme, window: &mut Window, ox: f32, oy: f32, w: f32, h: f32) {
    let Some(stops) = plain_stage_stops(theme) else {
        return;
    };
    gradient_bands(window, w, h, ox, oy, &stops, 32);
}

fn plain_stage_stops(theme: PlayerTheme) -> Option<Vec<(f32, Rgba)>> {
    match theme {
        PlayerTheme::Ink => Some(vec![
            (0., rgb(0xf6efdf)),
            (0.62, rgb(0xeadfcb)),
            (1., rgb(0xdccdaf)),
        ]),
        PlayerTheme::Cyber => Some(vec![
            (0., rgb(0x080b18)),
            (0.58, rgb(0x11152b)),
            (1., rgb(0x1c1038)),
        ]),
        PlayerTheme::Dj => Some(vec![
            (0., rgb(0x120a17)),
            (0.55, rgb(0x1d0f18)),
            (1., rgb(0x2a1017)),
        ]),
        PlayerTheme::Vapor => Some(vec![
            (0., rgb(0x2b1046)),
            (0.55, rgb(0x5b2a72)),
            (1., rgb(0x1a0a30)),
        ]),
        PlayerTheme::Classic => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_accent_wash(
    window: &mut Window,
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    accent: Rgba,
    secondary: Rgba,
    artwork: bool,
    light: bool,
    opacity: f32,
) {
    let strength = if light { 0.55 } else { 1.0 } * opacity.clamp(0., 1.);
    // A soft corner glow keeps the original artwork recognisable while making
    // the selected accent visible.
    for layer in 0..8 {
        let radius = h * (0.45 + layer as f32 * 0.24);
        fill_circle(
            window,
            ox + w * 0.86,
            oy + h * 0.42,
            radius,
            Rgba {
                a: 0.016 * strength * (1. - layer as f32 / 8.),
                ..accent
            },
        );
    }
    let top = if artwork { 0.012 } else { 0.035 };
    let bottom = if artwork { 0.075 } else { 0.16 };
    gradient_bands(
        window,
        w,
        h,
        ox,
        oy,
        &[
            (0., with_alpha(accent, 0.)),
            (0.62, with_alpha(secondary, top * strength)),
            (1., with_alpha(accent, bottom * strength)),
        ],
        24,
    );
}


fn paint_ink_stage(
    window: &mut Window,
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    time: f32,
    _playing: bool,
) {
    let paper_top = rgb(0xf6efdf);
    let paper_bottom = rgb(0xdccdaf);
    gradient_bands(
        window,
        w,
        h,
        ox,
        oy,
        &[(0., paper_top), (0.55, rgb(0xeadfcb)), (1., paper_bottom)],
        44,
    );
    // Washi fibres.
    for index in 0..26 {
        let k = index as f32 / 25.;
        let top = oy - 8.;
        let start_x = ox + w * k - 30.;
        stroke_line(
            window,
            start_x,
            top,
            start_x + h * 0.32,
            oy + h,
            0.7,
            Rgba {
                r: 0.47,
                g: 0.36,
                b: 0.20,
                a: 0.055,
            },
        );
    }
    for index in 0..14 {
        let k = index as f32 / 13.;
        stroke_line(
            window,
            ox + w * k,
            oy,
            ox + w * k + h * 0.24,
            oy + h,
            0.6,
            Rgba {
                r: 0.47,
                g: 0.36,
                b: 0.20,
                a: 0.035,
            },
        );
    }
    // Vermilion sun, painted in translucent washes.
    let sun_x = ox + w * 0.86;
    let sun_y = oy + h * 0.22;
    for layer in (0..12).rev() {
        let radius = 14. + layer as f32 * 7.5;
        fill_circle(
            window,
            sun_x,
            sun_y,
            radius,
            Rgba {
                r: 0.70,
                g: 0.23,
                b: 0.17,
                a: 0.024,
            },
        );
    }
    fill_circle(
        window,
        sun_x,
        sun_y,
        17.,
        Rgba {
            r: 0.70,
            g: 0.23,
            b: 0.17,
            a: 0.16,
        },
    );
    // Distant and near ink mountains.
    fill_polygon(
        window,
        &[
            (ox, oy + h * 0.79),
            (ox + w * 0.06, oy + h * 0.66),
            (ox + w * 0.15, oy + h * 0.73),
            (ox + w * 0.27, oy + h * 0.56),
            (ox + w * 0.36, oy + h * 0.69),
            (ox + w * 0.48, oy + h * 0.60),
            (ox + w * 0.61, oy + h * 0.77),
            (ox + w * 0.72, oy + h * 0.64),
            (ox + w * 0.84, oy + h * 0.75),
            (ox + w * 0.94, oy + h * 0.58),
            (ox + w, oy + h * 0.71),
            (ox + w, oy + h),
            (ox, oy + h),
        ],
        Rgba {
            r: 0.18,
            g: 0.15,
            b: 0.11,
            a: 0.13,
        },
    );
    fill_polygon(
        window,
        &[
            (ox, oy + h * 0.91),
            (ox + w * 0.10, oy + h * 0.80),
            (ox + w * 0.20, oy + h * 0.87),
            (ox + w * 0.34, oy + h * 0.72),
            (ox + w * 0.46, oy + h * 0.85),
            (ox + w * 0.60, oy + h * 0.79),
            (ox + w * 0.74, oy + h * 0.91),
            (ox + w * 0.86, oy + h * 0.83),
            (ox + w, oy + h * 0.90),
            (ox + w, oy + h),
            (ox, oy + h),
        ],
        Rgba {
            r: 0.13,
            g: 0.11,
            b: 0.08,
            a: 0.22,
        },
    );
    // Low mist.
    fill_rect(
        window,
        ox,
        oy + h * 0.70,
        w,
        h * 0.30,
        0.,
        Rgba {
            r: 0.96,
            g: 0.93,
            b: 0.85,
            a: 0.12,
        },
    );
    // Falling petals.
    for index in 0..10 {
        let speed = 0.045 + index as f32 * 0.006;
        let phase = (time * speed + index as f32 * 0.137) % 1.;
        let petal_x =
            ox + w * (index as f32 / 10.) + (time * 0.5 + index as f32).sin() * 22. + phase * 54.;
        let petal_y = oy - 12. + phase * (h + 24.);
        let size = 4.5 + (index % 3) as f32 * 1.4;
        let alpha = (1. - phase).min(1.) * 0.5;
        fill_rect(
            window,
            petal_x,
            petal_y,
            size,
            size * 0.62,
            size * 0.31,
            Rgba {
                r: 0.76,
                g: 0.42,
                b: 0.44,
                a: alpha,
            },
        );
    }
    // Gold frame with corner brackets.
    let inset = 11.;
    stroke_rect(
        window,
        ox + inset,
        oy + inset,
        w - inset * 2.,
        h - inset * 2.,
        9.,
        1.,
        Rgba {
            r: 0.41,
            g: 0.31,
            b: 0.17,
            a: 0.24,
        },
    );
    let bracket = rgb(0xa97e3f);
    let bracket_alpha = Rgba { a: 0.55, ..bracket };
    stroke_line(
        window,
        ox + 20.,
        oy + 20.,
        ox + 46.,
        oy + 20.,
        1.,
        bracket_alpha,
    );
    stroke_line(
        window,
        ox + 20.,
        oy + 20.,
        ox + 20.,
        oy + 46.,
        1.,
        bracket_alpha,
    );
    stroke_line(
        window,
        ox + w - 20.,
        oy + h - 20.,
        ox + w - 46.,
        oy + h - 20.,
        1.,
        bracket_alpha,
    );
    stroke_line(
        window,
        ox + w - 20.,
        oy + h - 20.,
        ox + w - 20.,
        oy + h - 46.,
        1.,
        bracket_alpha,
    );
}

fn paint_cyber_stage(
    window: &mut Window,
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    time: f32,
    playing: bool,
) {
    gradient_bands(
        window,
        w,
        h,
        ox,
        oy,
        &[
            (0., rgb(0x04050c)),
            (0.58, rgb(0x070a16)),
            (1., rgb(0x0a0c1c)),
        ],
        40,
    );
    glow(window, ox + w * 0.5, oy + h * 1.08, 320., rgb(0xff2bd6), 8);
    glow(window, ox + w * 0.10, oy - h * 0.15, 220., rgb(0x24f0ff), 7);
    // Light beams.
    for (left, angle, color) in [(0.18, 0.24, rgb(0xff2bd6)), (0.76, -0.19, rgb(0x24f0ff))] {
        let top_x = ox + w * left;
        let bottom_x = top_x + (h * 1.8) * angle;
        stroke_line(
            window,
            top_x,
            oy - h,
            bottom_x,
            oy + h,
            10.,
            with_alpha(color, 0.035),
        );
        stroke_line(
            window,
            top_x,
            oy - h,
            bottom_x,
            oy + h,
            1.2,
            with_alpha(color, 0.22),
        );
    }
    // Perspective grid.
    let horizon = oy + h * 0.60;
    let grid_color = Rgba {
        r: 0.14,
        g: 0.94,
        b: 1.0,
        a: 0.12,
    };
    for index in 0..=18 {
        let k = index as f32 / 18.;
        let bottom_x = ox + w * k;
        let top_x = ox + w * 0.5 + (bottom_x - ox - w * 0.5) * 0.10;
        stroke_line(window, top_x, horizon, bottom_x, oy + h, 1., grid_color);
    }
    let scroll = (time * 0.22) % 1.;
    for index in 0..12 {
        let k = (index as f32 + scroll) / 12.;
        let line_y = horizon + (h - (horizon - oy)) * k * k;
        let alpha = 0.04 + k * 0.10;
        stroke_line(
            window,
            ox,
            line_y,
            ox + w,
            line_y,
            1.,
            Rgba {
                a: alpha,
                ..grid_color
            },
        );
    }
    // Hologram scanlines.
    for index in 0..(h / 3.) as usize {
        fill_rect(
            window,
            ox,
            oy + index as f32 * 3.,
            w,
            1.,
            0.,
            Rgba {
                r: 1.,
                g: 1.,
                b: 1.,
                a: 0.022,
            },
        );
    }
    // Frame.
    let inset = 10.;
    stroke_rect(
        window,
        ox + inset,
        oy + inset,
        w - inset * 2.,
        h - inset * 2.,
        0.,
        1.,
        Rgba {
            r: 0.14,
            g: 0.94,
            b: 1.0,
            a: 0.22,
        },
    );
    let corner = Rgba {
        r: 0.14,
        g: 0.94,
        b: 1.0,
        a: 0.72,
    };
    for (cx, cy, sx, sy) in [
        (ox + inset, oy + inset, 1., 1.),
        (ox + w - inset, oy + inset, -1., 1.),
        (ox + inset, oy + h - inset, 1., -1.),
        (ox + w - inset, oy + h - inset, -1., -1.),
    ] {
        stroke_line(window, cx, cy, cx + 28. * sx, cy, 2., corner);
        stroke_line(window, cx, cy, cx, cy + 28. * sy, 2., corner);
    }
    // Beat-driven bloom along the bottom.
    if playing {
        let pulse = beat_pulse(time);
        fill_rect(
            window,
            ox,
            oy + h - 2.,
            w,
            2. + pulse * 3.,
            0.,
            Rgba {
                r: 0.14,
                g: 0.94,
                b: 1.0,
                a: 0.05 + pulse * 0.14,
            },
        );
    }
}

fn paint_dj_stage(window: &mut Window, ox: f32, oy: f32, w: f32, h: f32, time: f32, playing: bool) {
    gradient_bands(
        window,
        w,
        h,
        ox,
        oy,
        &[
            (0., rgb(0x08060c)),
            (0.55, rgb(0x0b0811)),
            (1., rgb(0x06050a)),
        ],
        34,
    );
    glow(window, ox + w * 0.74, oy - h * 0.1, 330., rgb(0xa24bff), 8);
    glow(window, ox + w * 0.16, oy + h * 1.1, 280., rgb(0xff8a1f), 7);
    // Rotating light beams.
    let beam_origin_x = ox + w * 0.5;
    let beam_origin_y = oy + h * 0.42;
    for index in 0..6 {
        let angle = time * 0.16 + index as f32 * std::f32::consts::PI / 3.;
        let spread = 0.045;
        let length = h * 3.2;
        let color = if index % 2 == 0 {
            rgb(0xff8a1f)
        } else {
            rgb(0xa24bff)
        };
        let points = [
            (beam_origin_x, beam_origin_y),
            (
                beam_origin_x + length * (angle - spread).cos(),
                beam_origin_y + length * (angle - spread).sin(),
            ),
            (
                beam_origin_x + length * (angle + spread).cos(),
                beam_origin_y + length * (angle + spread).sin(),
            ),
        ];
        fill_polygon(window, &points, with_alpha(color, 0.045));
    }
    // Floor grid.
    let floor_top = oy + h * 0.70;
    let floor_color = Rgba {
        r: 1.0,
        g: 0.54,
        b: 0.12,
        a: 0.13,
    };
    for index in 0..=12 {
        let k = index as f32 / 12.;
        let bottom_x = ox + w * k;
        let top_x = ox + w * 0.5 + (bottom_x - ox - w * 0.5) * 0.36;
        stroke_line(window, top_x, floor_top, bottom_x, oy + h, 1., floor_color);
    }
    for index in 0..6 {
        let k = index as f32 / 6.;
        let line_y = floor_top + (h - (floor_top - oy)) * k * k;
        stroke_line(
            window,
            ox,
            line_y,
            ox + w,
            line_y,
            1.,
            Rgba {
                a: 0.06 + k * 0.08,
                ..floor_color
            },
        );
    }
    // Console surface.
    let inset_x = 13.;
    let inset_y = 11.;
    fill_rect(
        window,
        ox + inset_x,
        oy + inset_y,
        w - inset_x * 2.,
        h - inset_y * 2.,
        13.,
        Rgba {
            r: 0.09,
            g: 0.07,
            b: 0.11,
            a: 0.42,
        },
    );
    stroke_rect(
        window,
        ox + inset_x,
        oy + inset_y,
        w - inset_x * 2.,
        h - inset_y * 2.,
        13.,
        1.,
        Rgba {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 0.08,
        },
    );
    let accent_y = oy + inset_y;
    let accent_x = ox + inset_x + 18.;
    let accent_w = (w - (inset_x + 18.) * 2.) / 3.;
    fill_rect(
        window,
        accent_x,
        accent_y,
        accent_w,
        1.6,
        0.8,
        with_alpha(rgb(0xff8a1f), 0.55),
    );
    fill_rect(
        window,
        accent_x + accent_w,
        accent_y,
        accent_w,
        1.6,
        0.8,
        with_alpha(rgb(0xa24bff), 0.45),
    );
    fill_rect(
        window,
        accent_x + accent_w * 2.,
        accent_y,
        accent_w,
        1.6,
        0.8,
        with_alpha(rgb(0xff8a1f), 0.22),
    );
    // Strobe bloom on the beat.
    if playing {
        let pulse = beat_pulse(time);
        fill_rect(
            window,
            ox,
            oy,
            w,
            h,
            0.,
            Rgba {
                r: 1.,
                g: 0.74,
                b: 0.55,
                a: pulse * 0.045,
            },
        );
    }
}

fn paint_vapor_stage(
    window: &mut Window,
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    time: f32,
    _playing: bool,
) {
    let sky = [
        (0.00, rgb(0x241241)),
        (0.30, rgb(0x5a2a74)),
        (0.52, rgb(0xb34b86)),
        (0.62, rgb(0xff8f9c)),
        (0.70, rgb(0xffc48a)),
        (0.72, rgb(0x1a0f33)),
        (1.00, rgb(0x0e0820)),
    ];
    gradient_bands(window, w, h, ox, oy, &sky, 54);
    // Sun.
    let sun_x = ox + w * 0.52;
    let sun_y = oy + h * 0.19;
    let sun_r = h * 0.36;
    glow(window, sun_x, sun_y, sun_r * 1.6, rgb(0xff78aa), 8);
    let sun_top = rgb(0xfff3b8);
    let sun_bottom = rgb(0xff5aa8);
    for index in 0..40 {
        let k = index as f32 / 39.;
        let dy = -sun_r + k * sun_r * 2.;
        let half = (sun_r * sun_r - dy * dy).max(0.).sqrt();
        fill_rect(
            window,
            sun_x - half,
            sun_y + dy,
            half * 2.,
            sun_r * 2. / 40. + 1.,
            0.,
            with_alpha(mix(sun_top, sun_bottom, k), 0.48),
        );
    }
    // Stripes cut through the lower disc.
    for index in 0..7 {
        let dy = sun_r * 0.05 + index as f32 * 9.;
        if dy > sun_r {
            break;
        }
        let half = (sun_r * sun_r - dy * dy).max(0.).sqrt();
        fill_rect(
            window,
            sun_x - half,
            sun_y + dy,
            half * 2.,
            3.5,
            0.,
            Rgba {
                r: 0.14,
                g: 0.07,
                b: 0.23,
                a: 0.30,
            },
        );
    }
    // Floating orb and pyramid.
    let orb_y = oy + h * 0.26 + (time * 1.1).sin() * 5.;
    fill_circle(
        window,
        ox + w * 0.055,
        orb_y,
        24.,
        Rgba {
            r: 1.,
            g: 0.70,
            b: 0.89,
            a: 0.28,
        },
    );
    fill_circle(
        window,
        ox + w * 0.045,
        orb_y - 7.,
        8.,
        Rgba {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 0.28,
        },
    );
    fill_polygon(
        window,
        &[
            (ox + w * 0.93, oy + h * 0.18),
            (ox + w * 0.973, oy + h * 0.32),
            (ox + w * 0.887, oy + h * 0.32),
        ],
        Rgba {
            r: 0.72,
            g: 0.65,
            b: 1.,
            a: 0.32,
        },
    );
    // Grid floor.
    let horizon = oy + h * 0.70;
    let grid_cyan = Rgba {
        r: 0.40,
        g: 0.88,
        b: 1.,
        a: 0.28,
    };
    let grid_pink = Rgba {
        r: 1.,
        g: 0.48,
        b: 0.85,
        a: 0.24,
    };
    for index in 0..=14 {
        let k = index as f32 / 14.;
        let bottom_x = ox + w * k;
        let top_x = ox + w * 0.5 + (bottom_x - ox - w * 0.5) * 0.22;
        stroke_line(window, top_x, horizon, bottom_x, oy + h, 1., grid_cyan);
    }
    let scroll = (time * 0.32) % 1.;
    for index in 0..8 {
        let k = (index as f32 + scroll) / 8.;
        let line_y = horizon + (h - (horizon - oy)) * k * k;
        stroke_line(window, ox, line_y, ox + w, line_y, 1., grid_pink);
    }
    // VHS scanlines and tracking bar.
    for index in 0..(h / 3.) as usize {
        fill_rect(
            window,
            ox,
            oy + index as f32 * 3.,
            w,
            1.,
            0.,
            Rgba {
                r: 0.08,
                g: 0.03,
                b: 0.14,
                a: 0.12,
            },
        );
    }
    let tracking = ((time * 0.05) % 1.) * h;
    fill_rect(
        window,
        ox + 14.,
        oy + tracking,
        w - 28.,
        2.,
        1.,
        Rgba {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 0.18,
        },
    );
    // Shade + glass panel.
    gradient_bands(
        window,
        w,
        h,
        ox,
        oy + h * 0.18,
        &[
            (
                0.,
                Rgba {
                    r: 0.05,
                    g: 0.03,
                    b: 0.10,
                    a: 0.0,
                },
            ),
            (
                0.55,
                Rgba {
                    r: 0.05,
                    g: 0.03,
                    b: 0.10,
                    a: 0.16,
                },
            ),
            (
                1.,
                Rgba {
                    r: 0.04,
                    g: 0.02,
                    b: 0.08,
                    a: 0.34,
                },
            ),
        ],
        24,
    );
    fill_rect(
        window,
        ox + 14.,
        oy + 12.,
        w - 28.,
        h - 24.,
        16.,
        Rgba {
            r: 0.13,
            g: 0.06,
            b: 0.21,
            a: 0.30,
        },
    );
    stroke_rect(
        window,
        ox + 14.,
        oy + 12.,
        w - 28.,
        h - 24.,
        16.,
        1.,
        Rgba {
            r: 1.,
            g: 0.96,
            b: 1.,
            a: 0.24,
        },
    );
}

// ---------------------------------------------------------------------------
// Mini player backgrounds
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn paint_mini_background(
    theme: PlayerTheme,
    window: &mut Window,
    bounds: Bounds<Pixels>,
    time: f32,
    playing: bool,
    opacity: f32,
    background: bool,
    accent: Option<(Rgba, Rgba)>,
) {
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    if w < 8. || h < 8. {
        return;
    }
    let ox = bounds.origin.x.as_f32();
    let oy = bounds.origin.y.as_f32();
    let opacity = opacity.clamp(0.4, 1.);
    let tint = |color: Rgba| with_alpha(color, opacity);
    if !background {
        if let Some(stops) = plain_stage_stops(theme) {
            let tinted: Vec<(f32, Rgba)> = stops
                .iter()
                .map(|(position, color)| (*position, tint(*color)))
                .collect();
            gradient_bands(window, w, h, ox, oy, &tinted, 24);
        }
        if let Some((accent, secondary)) = accent {
            paint_accent_wash(
                window, ox, oy, w, h, accent, secondary, false, style(theme).light, opacity,
            );
        }
        return;
    }
    match theme {
        PlayerTheme::Ink => {
            gradient_bands(
                window,
                w,
                h,
                ox,
                oy,
                &[
                    (0., rgb(0xf6efdf)),
                    (0.6, rgb(0xebdfc9)),
                    (1., rgb(0xdccdaf)),
                ],
                24,
            );
            for layer in (0..5).rev() {
                fill_circle(
                    window,
                    ox + w * 0.62,
                    oy + h * 0.18,
                    9. + layer as f32 * 5.,
                    tint(Rgba {
                        r: 0.70,
                        g: 0.23,
                        b: 0.17,
                        a: 0.05,
                    }),
                );
            }
            fill_polygon(
                window,
                &[
                    (ox, oy + h * 0.82),
                    (ox + w * 0.14, oy + h * 0.70),
                    (ox + w * 0.28, oy + h * 0.80),
                    (ox + w * 0.46, oy + h * 0.64),
                    (ox + w * 0.66, oy + h * 0.82),
                    (ox + w * 0.84, oy + h * 0.68),
                    (ox + w, oy + h * 0.80),
                    (ox + w, oy + h),
                    (ox, oy + h),
                ],
                tint(Rgba {
                    r: 0.16,
                    g: 0.13,
                    b: 0.09,
                    a: 0.18,
                }),
            );
            fill_rect(
                window,
                ox,
                oy + h * 0.72,
                w,
                h * 0.28,
                0.,
                tint(Rgba {
                    r: 0.96,
                    g: 0.93,
                    b: 0.85,
                    a: 0.12,
                }),
            );
            stroke_rect(
                window,
                ox + 6.,
                oy + 6.,
                w - 12.,
                h - 12.,
                12.,
                1.,
                tint(Rgba {
                    r: 0.41,
                    g: 0.31,
                    b: 0.17,
                    a: 0.28,
                }),
            );
        }
        PlayerTheme::Cyber => {
            gradient_bands(
                window,
                w,
                h,
                ox,
                oy,
                &[(0., rgb(0x04050c)), (1., rgb(0x0a0c1c))],
                18,
            );
            glow(
                window,
                ox + w * 0.7,
                oy + h * 1.1,
                150.,
                tint(rgb(0xff2bd6)),
                6,
            );
            glow(
                window,
                ox + w * 0.1,
                oy - h * 0.2,
                120.,
                tint(rgb(0x24f0ff)),
                5,
            );
            let horizon = oy + h * 0.62;
            for index in 0..=12 {
                let k = index as f32 / 12.;
                stroke_line(
                    window,
                    ox + w * 0.5 + (w * k - w * 0.5) * 0.2,
                    horizon,
                    ox + w * k,
                    oy + h,
                    1.,
                    tint(Rgba {
                        r: 0.14,
                        g: 0.94,
                        b: 1.,
                        a: 0.14,
                    }),
                );
            }
            let scan = ((time * 0.3) % 1.) * h;
            fill_rect(
                window,
                ox,
                oy + scan,
                w,
                1.4,
                0.,
                tint(Rgba {
                    r: 0.14,
                    g: 0.94,
                    b: 1.,
                    a: 0.16,
                }),
            );
            stroke_rect(
                window,
                ox + 5.,
                oy + 5.,
                w - 10.,
                h - 10.,
                10.,
                1.,
                tint(Rgba {
                    r: 0.14,
                    g: 0.94,
                    b: 1.,
                    a: 0.26,
                }),
            );
        }
        PlayerTheme::Dj => {
            gradient_bands(
                window,
                w,
                h,
                ox,
                oy,
                &[(0., rgb(0x08060c)), (1., rgb(0x06050a))],
                16,
            );
            glow(
                window,
                ox + w * 0.25,
                oy + h * 1.2,
                160.,
                tint(rgb(0xff8a1f)),
                6,
            );
            glow(
                window,
                ox + w * 0.8,
                oy - h * 0.2,
                130.,
                tint(rgb(0xa24bff)),
                5,
            );
            for index in 0..=10 {
                let k = index as f32 / 10.;
                stroke_line(
                    window,
                    ox + w * 0.5 + (w * k - w * 0.5) * 0.4,
                    oy + h * 0.72,
                    ox + w * k,
                    oy + h,
                    1.,
                    tint(Rgba {
                        r: 1.,
                        g: 0.54,
                        b: 0.12,
                        a: 0.14,
                    }),
                );
            }
            if playing {
                let pulse = beat_pulse(time);
                fill_rect(
                    window,
                    ox + 5.,
                    oy + h - 7.,
                    w - 10.,
                    2.,
                    1.,
                    tint(Rgba {
                        r: 1.,
                        g: 0.54,
                        b: 0.12,
                        a: 0.12 + pulse * 0.24,
                    }),
                );
            }
            stroke_rect(
                window,
                ox + 5.,
                oy + 5.,
                w - 10.,
                h - 10.,
                12.,
                1.,
                tint(Rgba {
                    r: 1.,
                    g: 0.54,
                    b: 0.12,
                    a: 0.20,
                }),
            );
        }
        PlayerTheme::Vapor => {
            gradient_bands(
                window,
                w,
                h,
                ox,
                oy,
                &[
                    (0., rgb(0x241241)),
                    (0.38, rgb(0x7a357f)),
                    (0.60, rgb(0xff8f9c)),
                    (0.68, rgb(0xffc48a)),
                    (0.72, rgb(0x1a0f33)),
                    (1., rgb(0x0e0820)),
                ],
                30,
            );
            let sun_x = ox + w * 0.72;
            let sun_y = oy + h * 0.24;
            let sun_r = h * 0.15;
            glow(
                window,
                sun_x,
                sun_y,
                sun_r * 1.5,
                with_alpha(tint(rgb(0xff78aa)), 0.5),
                5,
            );
            for index in 0..12 {
                let k = index as f32 / 11.;
                let dy = -sun_r + k * sun_r * 2.;
                let half = (sun_r * sun_r - dy * dy).max(0.).sqrt();
                let color = mix(rgb(0xfff3b8), rgb(0xff5aa8), k);
                fill_rect(
                    window,
                    sun_x - half,
                    sun_y + dy,
                    half * 2.,
                    sun_r * 2. / 12. + 1.,
                    0.,
                    with_alpha(tint(color), 0.5),
                );
            }
            for index in 0..3 {
                let dy = sun_r * 0.15 + index as f32 * 4.;
                let half = (sun_r * sun_r - dy * dy).max(0.).sqrt();
                fill_rect(
                    window,
                    sun_x - half,
                    sun_y + dy,
                    half * 2.,
                    1.6,
                    0.,
                    tint(Rgba {
                        r: 0.14,
                        g: 0.07,
                        b: 0.23,
                        a: 0.22,
                    }),
                );
            }
            let horizon = oy + h * 0.70;
            for index in 0..=10 {
                let k = index as f32 / 10.;
                stroke_line(
                    window,
                    ox + w * 0.5 + (w * k - w * 0.5) * 0.3,
                    horizon,
                    ox + w * k,
                    oy + h,
                    1.,
                    tint(Rgba {
                        r: 0.40,
                        g: 0.88,
                        b: 1.,
                        a: 0.20,
                    }),
                );
            }
            fill_rect(
                window,
                ox + 5.,
                oy + 5.,
                w - 10.,
                h - 10.,
                12.,
                tint(Rgba {
                    r: 0.13,
                    g: 0.06,
                    b: 0.21,
                    a: 0.34,
                }),
            );
            stroke_rect(
                window,
                ox + 5.,
                oy + 5.,
                w - 10.,
                h - 10.,
                12.,
                1.,
                tint(Rgba {
                    r: 1.,
                    g: 0.96,
                    b: 1.,
                    a: 0.30,
                }),
            );
        }
        PlayerTheme::Classic => {}
    }
    if let Some((accent, secondary)) = accent {
        paint_accent_wash(
            window, ox, oy, w, h, accent, secondary, true, style(theme).light, opacity,
        );
    }
}

// ---------------------------------------------------------------------------
// Progress visualisation state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    age: f32,
    life: f32,
    size: f32,
    kind: u8,
}

pub struct ProgressVisual {
    bars: Vec<f32>,
    particles: Vec<Particle>,
    energy: f32,
    music: f32,
    emit: f32,
    seed: u32,
    theme: Option<PlayerTheme>,
}

impl Default for ProgressVisual {
    fn default() -> Self {
        Self {
            bars: Vec::new(),
            particles: Vec::new(),
            energy: 0.,
            music: 0.,
            emit: 0.,
            seed: 0x9e37_79b9,
            theme: None,
        }
    }
}

impl ProgressVisual {
    fn reset(&mut self) {
        self.bars.clear();
        self.particles.clear();
        self.energy = 0.;
        self.emit = 0.;
    }

    fn rand(&mut self) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / 16_777_216.
    }

    fn advance(&mut self, theme: PlayerTheme, playing: bool, dt: f32) {
        if self.theme != Some(theme) {
            self.reset();
            self.theme = Some(theme);
        }
        let dt = dt.clamp(0.001, 0.05);
        if playing {
            self.music += dt;
        }
        let target = if playing { 1. } else { 0.16 };
        self.energy = lerp(self.energy, target, 1. - 0.01_f32.powf(dt));
    }

    fn spawn(&mut self, particle: Particle) {
        if self.particles.len() < 140 {
            self.particles.push(particle);
        }
    }

    fn update_particles(&mut self, dt: f32, gravity: f32, limit: usize) {
        for particle in &mut self.particles {
            particle.age += dt;
            particle.vy += gravity * dt;
            particle.x += particle.vx * dt;
            particle.y += particle.vy * dt;
        }
        self.particles
            .retain(|particle| particle.age < particle.life);
        let excess = self.particles.len().saturating_sub(limit);
        if excess > 0 {
            self.particles.drain(0..excess);
        }
    }

    fn bars_for(&mut self, count: usize) -> &mut Vec<f32> {
        if self.bars.len() != count {
            self.bars.resize(count, 0.);
        }
        &mut self.bars
    }
}

// ---------------------------------------------------------------------------
// Progress painting
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn paint_progress(
    theme: PlayerTheme,
    window: &mut Window,
    bounds: Bounds<Pixels>,
    visual: &mut ProgressVisual,
    ratio: f32,
    dt: f32,
    playing: bool,
    hover: Option<f32>,
    accent: Option<(Rgba, Rgba)>,
) {
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    if w < 12. || h < 8. {
        return;
    }
    visual.advance(theme, playing, dt);
    let ox = bounds.origin.x.as_f32();
    let oy = bounds.origin.y.as_f32();
    match theme {
        PlayerTheme::Ink => {
            paint_ink_progress(window, ox, oy, w, h, visual, ratio, dt, playing, hover, accent)
        }
        PlayerTheme::Cyber => {
            paint_cyber_progress(window, ox, oy, w, h, visual, ratio, dt, playing, hover, accent)
        }
        PlayerTheme::Dj => {
            paint_dj_progress(window, ox, oy, w, h, visual, ratio, dt, playing, hover, accent)
        }
        PlayerTheme::Vapor => {
            paint_vapor_progress(window, ox, oy, w, h, visual, ratio, dt, playing, hover, accent)
        }
        PlayerTheme::Classic => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_ink_progress(
    window: &mut Window,
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    visual: &mut ProgressVisual,
    ratio: f32,
    dt: f32,
    playing: bool,
    hover: Option<f32>,
    accent: Option<(Rgba, Rgba)>,
) {
    let time = visual.music;
    let play_x = ox + 5. + ratio.clamp(0., 1.) * (w - 10.).max(1.);
    let base = oy + h - 10.;
    let pitch = 12.;
    let count = ((w / pitch) as usize).max(10);
    let energy = visual.energy;
    // Hand-drawn baseline.
    let mut previous = (ox, base);
    for index in 1..=((w / 4.) as usize) {
        let x = ox + index as f32 * 4.;
        let y = base + (x * 0.026).sin() * 0.8 + (x * 0.011 + 1.7).sin() * 0.7;
        stroke_line(
            window,
            previous.0,
            previous.1,
            x,
            y,
            1.,
            Rgba {
                r: 0.20,
                g: 0.17,
                b: 0.13,
                a: 0.34,
            },
        );
        previous = (x, y);
    }
    let bars = visual.bars_for(count);
    for (index, bar) in bars.iter_mut().enumerate() {
        let x = ox + (index as f32 + 0.5) * pitch;
        let value = spectrum(index, time);
        let played = x <= play_x;
        let target = if played {
            ((0.30 + 0.70 * value) * energy).clamp(0.05, 1.)
        } else {
            0.10 + 0.24 * value
        };
        let speed: f32 = if played && target > *bar { 0.004 } else { 0.08 };
        *bar = lerp(*bar, target, 1. - speed.powf(dt));
    }
    let ink_top = rgb(0x3a3226);
    let ink_bottom = rgb(0x1d1811);
    let primary = accent
        .map(|value| value.0)
        .unwrap_or_else(|| rgb(0xa53326));
    let gold = accent
        .map(|value| value.1)
        .unwrap_or_else(|| rgb(0xa97e3f));
    let bars = visual.bars.clone();
    // Ink wash under the played bars.
    let mut wash = PathBuilder::fill();
    wash.move_to(point(px(ox), px(base)));
    let mut edge_x = ox;
    for (index, bar) in bars.iter().enumerate() {
        let x = ox + (index as f32 + 0.5) * pitch;
        if x > play_x {
            break;
        }
        let bar_height = 2.0 + bar * (h - 12.);
        wash.line_to(point(px(x), px(base - bar_height)));
        edge_x = x;
    }
    wash.line_to(point(px(edge_x), px(base)));
    wash.close();
    if let Ok(path) = wash.build() {
        window.paint_path(
            path,
            Hsla::from(Rgba {
                r: 0.14,
                g: 0.11,
                b: 0.08,
                a: 0.10,
            }),
        );
    }
    for (index, bar) in bars.iter().enumerate() {
        let x = ox + (index as f32 + 0.5) * pitch;
        let played = x <= play_x;
        let bar_height = 2.0 + bar * (h - 12.);
        let bar_width = if played { 6.4 } else { 4.2 };
        let wobble = 0.68 + 0.32 * (index as f32 * 1.37).sin().abs();
        if played {
            fill_rect(
                window,
                x - bar_width / 2.,
                base - bar_height,
                bar_width,
                bar_height,
                bar_width / 2.,
                with_alpha(
                    mix(ink_top, ink_bottom, (bar_height / (h - 12.)).clamp(0., 1.)),
                    wobble,
                ),
            );
            fill_circle(
                window,
                x,
                base - bar_height,
                1.2,
                Rgba { a: 0.72, ..gold },
            );
        } else {
            fill_rect(
                window,
                x - bar_width / 2.,
                base - bar_height,
                bar_width,
                bar_height,
                bar_width / 2.,
                Rgba {
                    r: 0.27,
                    g: 0.23,
                    b: 0.16,
                    a: 0.23,
                },
            );
        }
    }
    // Red glimmer around the brush head.
    glow(window, play_x, base - 10., 26., primary, 6);
    // Brush silhouette.
    fill_polygon(
        window,
        &[
            (play_x - 1.4, base - 24.),
            (play_x + 4.6, base - 18.),
            (play_x + 3.2, base + 3.),
            (play_x, base + 5.),
            (play_x - 3.2, base + 3.),
            (play_x - 4.2, base - 17.),
        ],
        Rgba {
            r: 0.11,
            g: 0.09,
            b: 0.07,
            a: 0.95,
        },
    );
    fill_circle(window, play_x, base + 2., 3.4, primary);
    fill_circle(window, play_x, base + 2., 1.2, rgb(0xf6ead0));
    // Ink spray and drips.
    if playing {
        visual.emit += dt * 12.;
        while visual.emit >= 1. {
            visual.emit -= 1.;
            let rand_x = visual.rand();
            let rand_y = visual.rand();
            let rand_v = visual.rand();
            let hot = visual.rand() < 0.18;
            let life = 0.8 + visual.rand() * 0.8;
            let size = 0.8 + visual.rand() * 1.4;
            visual.spawn(Particle {
                x: ox + rand_x * (play_x - ox).max(1.),
                y: base - 2.,
                vx: (rand_y - 0.5) * 4.,
                vy: -6. - rand_v * 12.,
                age: 0.,
                life,
                size,
                kind: if hot { 1 } else { 0 },
            });
        }
        if visual.rand() < dt * 2.2 {
            let rand_x = visual.rand();
            let vx = (visual.rand() - 0.5) * 2.;
            let vy = 8. + visual.rand() * 16.;
            let life = 0.55 + visual.rand() * 0.45;
            visual.spawn(Particle {
                x: play_x + (rand_x - 0.5) * 6.,
                y: base - 24.,
                vx,
                vy,
                age: 0.,
                life,
                size: 1.,
                kind: 2,
            });
        }
    }
    visual.update_particles(dt, 0., 52);
    for particle in &visual.particles {
        let alpha = (1. - particle.age / particle.life).clamp(0., 1.);
        match particle.kind {
            2 => {
                if particle.vy > 0. {
                    fill_rect(
                        window,
                        particle.x - 0.6,
                        particle.y,
                        1.2,
                        3.2,
                        0.6,
                        Rgba {
                            r: 0.14,
                            g: 0.11,
                            b: 0.08,
                            a: alpha * 0.5,
                        },
                    );
                }
            }
            1 => fill_circle(
                window,
                particle.x,
                particle.y,
                particle.size * (0.5 + alpha * 0.5),
                Rgba { a: alpha * 0.8, ..gold },
            ),
            _ => fill_circle(
                window,
                particle.x,
                particle.y,
                particle.size * (0.5 + alpha * 0.5),
                Rgba {
                    r: 0.14,
                    g: 0.11,
                    b: 0.08,
                    a: alpha * 0.55,
                },
            ),
        }
    }
    // Cinnabar ripple.
    let phase = (time * 1.5) % 1.;
    stroke_circle(
        window,
        play_x,
        base + 1.,
        8. + phase * 26.,
        1.,
        Rgba {
            a: 0.12 * (1. - phase),
            ..primary
        },
    );
    paint_hover_guide(
        window,
        ox,
        oy,
        w,
        h,
        hover,
        base,
        Rgba {
            r: 0.43,
            g: 0.34,
            b: 0.20,
            a: 0.5,
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_cyber_progress(
    window: &mut Window,
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    visual: &mut ProgressVisual,
    ratio: f32,
    dt: f32,
    playing: bool,
    hover: Option<f32>,
    accent: Option<(Rgba, Rgba)>,
) {
    let time = visual.music;
    let play_x = ox + 12. + ratio.clamp(0., 1.) * (w - 24.).max(1.);
    let rail_y = oy + h - 8.;
    let pitch = 8.5;
    let count = ((w / pitch) as usize).max(8);
    let energy = visual.energy;
    let cyan = accent.map(|value| value.0).unwrap_or_else(|| rgb(0x24f0ff));
    let blue = rgb(0x6f8dff);
    let magenta = accent
        .map(|value| value.1)
        .unwrap_or_else(|| rgb(0xff2bd6));
    // Baseline ticks.
    for index in 0..((w / 26.) as usize) {
        fill_rect(
            window,
            ox + index as f32 * 26.,
            rail_y + 5.,
            1.,
            3.,
            0.,
            with_alpha(cyan, 0.12),
        );
    }
    // Segmented rail.
    for index in 0..((w / 10.) as usize) {
        let x = ox + index as f32 * 10.;
        let played = x < play_x;
        fill_rect(
            window,
            x + 1.,
            rail_y - 1.5,
            7.,
            3.,
            0.,
            if played {
                let k = ((x - ox) / (play_x - ox).max(1.)).clamp(0., 1.);
                if k < 0.62 {
                    mix(cyan, blue, k / 0.62)
                } else {
                    mix(blue, magenta, (k - 0.62) / 0.38)
                }
            } else {
                Rgba {
                    r: 0.29,
                    g: 0.40,
                    b: 0.63,
                    a: 0.20,
                }
            },
        );
    }
    let bars = visual.bars_for(count);
    for (index, bar) in bars.iter_mut().enumerate() {
        let x = ox + (index as f32 + 0.5) * pitch;
        let value = spectrum(index, time);
        let played = x <= play_x;
        let target = if played {
            ((0.08 + 0.92 * value) * energy).clamp(0.03, 1.)
        } else {
            0.06 + 0.18 * value
        };
        let speed: f32 = if played && target > *bar { 0.002 } else { 0.06 };
        *bar = lerp(*bar, target, 1. - speed.powf(dt));
    }
    let bars = visual.bars.clone();
    for (index, bar) in bars.iter().enumerate() {
        let x = ox + (index as f32 + 0.5) * pitch;
        let played = x <= play_x;
        let mut bar_height = 1.5 + bar * (h * 0.28);
        let mut glitch_offset = 0.;
        if played && (time * 7.3 + index as f32 * 2.1).sin() > 0.965 {
            glitch_offset = if (time * 31. + index as f32).sin() > 0. {
                4.
            } else {
                -4.
            };
            bar_height *= 1.16;
        }
        let color = if played {
            let k = ((x - ox) / (play_x - ox).max(1.)).clamp(0., 1.);
            if k < 0.55 {
                mix(cyan, rgb(0x58c8ff), k / 0.55)
            } else {
                mix(rgb(0x58c8ff), magenta, (k - 0.55) / 0.45)
            }
        } else {
            Rgba {
                r: 0.33,
                g: 0.43,
                b: 0.67,
                a: 0.32,
            }
        };
        let mut y = rail_y - 9.;
        while y > rail_y - 9. - bar_height {
            fill_rect(window, x - 2. + glitch_offset, y - 2., 4., 2., 0., color);
            y -= 4.;
        }
        if glitch_offset != 0. {
            fill_rect(
                window,
                x - 2. + glitch_offset,
                rail_y - 9. - bar_height,
                4.,
                2.,
                0.,
                Rgba {
                    r: 1.,
                    g: 1.,
                    b: 1.,
                    a: 0.65,
                },
            );
        }
    }
    // Pixel rain.
    if playing {
        visual.emit += dt * 30.;
        while visual.emit >= 1. {
            visual.emit -= 1.;
            let rand_x = visual.rand();
            let vx = (visual.rand() - 0.5) * 10.;
            let vy = 26. + visual.rand() * 52.;
            let life = 0.35 + visual.rand() * 0.5;
            let size = 0.7 + visual.rand() * 1.2;
            let kind = if visual.rand() > 0.55 { 2 } else { 0 };
            visual.spawn(Particle {
                x: ox + rand_x * (play_x - ox).max(2.),
                y: rail_y - 12.,
                vx,
                vy,
                age: 0.,
                life,
                size,
                kind,
            });
        }
    }
    visual.update_particles(dt, 0., 110);
    for particle in &visual.particles {
        if particle.y > oy + h {
            continue;
        }
        let alpha = (1. - particle.age / particle.life).clamp(0., 1.);
        let color = if particle.kind == 2 { magenta } else { cyan };
        fill_rect(
            window,
            particle.x,
            particle.y,
            particle.size,
            particle.size * 2.2,
            0.,
            with_alpha(color, alpha * 0.72),
        );
    }
    // Scanline.
    let scan_y = oy + ((time * 30.) % (h + 30.)) - 15.;
    fill_rect(
        window,
        ox,
        scan_y - 4.,
        w,
        8.,
        0.,
        Rgba {
            r: 0.14,
            g: 0.94,
            b: 1.,
            a: 0.055,
        },
    );
    // Head glow, needle and diamond.
    for index in (0..6).rev() {
        let alpha = 0.03 + index as f32 * 0.008;
        fill_rect(
            window,
            play_x - 12.,
            rail_y - 46.,
            24.,
            50.,
            0.,
            Rgba {
                r: 0.14,
                g: 0.94,
                b: 1.,
                a: alpha,
            },
        );
    }
    fill_rect(
        window,
        play_x - 0.5,
        rail_y - 38.,
        1.,
        42.,
        0.,
        Rgba {
            r: 0.94,
            g: 1.,
            b: 1.,
            a: 0.92,
        },
    );
    fill_polygon(
        window,
        &[
            (play_x, rail_y - 8.),
            (play_x + 5., rail_y),
            (play_x, rail_y + 8.),
            (play_x - 5., rail_y),
        ],
        Rgba {
            r: 0.92,
            g: 1.,
            b: 1.,
            a: 0.95,
        },
    );
    stroke_circle(window, play_x, rail_y, 11., 1., with_alpha(cyan, 0.4));
    // Occasional glitch slice.
    if (time * 2.3).sin() > 0.93 {
        let band_y = oy + h * 0.22 + ((time * 9.1).sin() * 0.5 + 0.5) * h * 0.34;
        let offset = (time * 27.).sin() * 5.;
        fill_rect(
            window,
            ox + offset,
            band_y,
            play_x - ox,
            3.,
            0.,
            with_alpha(magenta, 0.10),
        );
        fill_rect(
            window,
            ox - offset,
            band_y + 4.,
            play_x - ox,
            2.,
            0.,
            with_alpha(cyan, 0.10),
        );
    }
    paint_hover_guide(window, ox, oy, w, h, hover, rail_y, with_alpha(cyan, 0.55));
}

#[allow(clippy::too_many_arguments)]
fn paint_dj_progress(
    window: &mut Window,
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    visual: &mut ProgressVisual,
    ratio: f32,
    dt: f32,
    playing: bool,
    hover: Option<f32>,
    accent: Option<(Rgba, Rgba)>,
) {
    let time = visual.music;
    let play_x = ox + 10. + ratio.clamp(0., 1.) * (w - 20.).max(1.);
    let center_y = oy + h * 0.38;
    let rail_y = oy + h - 10.;
    let pitch = 6.2;
    let count = ((w / pitch) as usize).max(12);
    let energy = visual.energy;
    fill_rect(
        window,
        ox,
        center_y - 0.5,
        w,
        1.,
        0.,
        Rgba {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 0.06,
        },
    );
    let hot_mid = accent
        .map(|value| value.0)
        .unwrap_or_else(|| rgb(0xff8a1f));
    let hot_end = accent
        .map(|value| value.1)
        .unwrap_or_else(|| rgb(0xff4d6d));
    let hot_start = with_alpha(hot_mid, 0.55);
    let bars = visual.bars_for(count);
    for (index, bar) in bars.iter_mut().enumerate() {
        let x = ox + (index as f32 + 0.5) * pitch;
        let value = spectrum(index, time);
        let played = x <= play_x;
        let target = if played {
            ((0.10 + 0.90 * value) * energy).clamp(0.03, 1.)
        } else {
            0.07 + 0.22 * value
        };
        let speed: f32 = if played && target > *bar { 0.003 } else { 0.07 };
        *bar = lerp(*bar, target, 1. - speed.powf(dt));
    }
    let bars = visual.bars.clone();
    for (index, bar) in bars.iter().enumerate() {
        let x = ox + (index as f32 + 0.5) * pitch;
        let played = x <= play_x;
        let bar_height = 1.6 + bar * (h * 0.32);
        let color = if played {
            let k = ((x - ox) / (play_x - ox).max(1.)).clamp(0., 1.);
            if k < 0.65 {
                mix(hot_start, hot_mid, k / 0.65)
            } else {
                mix(hot_mid, hot_end, (k - 0.65) / 0.35)
            }
        } else {
            Rgba {
                r: 0.63,
                g: 0.51,
                b: 0.75,
                a: 0.32,
            }
        };
        fill_rect(
            window,
            x - 2.1,
            center_y - bar_height,
            4.2,
            bar_height * 2.,
            2.,
            color,
        );
        if played {
            fill_circle(
                window,
                x,
                center_y - bar_height - 1.,
                0.9,
                with_alpha(rgb(0xffd36a), 0.6),
            );
            fill_circle(
                window,
                x,
                center_y + bar_height + 1.,
                0.9,
                with_alpha(rgb(0xffd36a), 0.6),
            );
        }
    }
    // Crossfader rail.
    fill_rect(
        window,
        ox,
        rail_y - 3.,
        w,
        6.,
        3.,
        Rgba {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 0.08,
        },
    );
    let rail_width = (play_x - ox).max(6.);
    fill_rect(
        window,
        ox,
        rail_y - 3.,
        rail_width,
        6.,
        3.,
        Rgba {
            r: 0.95,
            g: 0.40,
            b: 0.23,
            a: 0.55,
        },
    );
    for index in 0..((w / 36.) as usize) {
        fill_rect(
            window,
            ox + 24. + index as f32 * 36.,
            rail_y - 9.,
            1.,
            5.,
            0.,
            Rgba {
                r: 1.,
                g: 1.,
                b: 1.,
                a: 0.22,
            },
        );
    }
    glow(window, play_x, rail_y, 30., hot_mid, 6);
    // Fader knob.
    let knob_w = 18.;
    let knob_h = 20.;
    fill_rect(
        window,
        play_x - knob_w / 2.,
        rail_y - knob_h / 2.,
        knob_w,
        knob_h,
        4.,
        rgb(0xc8beb0),
    );
    fill_rect(
        window,
        play_x - knob_w / 2.,
        rail_y - knob_h / 2.,
        knob_w,
        knob_h * 0.45,
        4.,
        rgb(0xf7efe2),
    );
    fill_rect(
        window,
        play_x - knob_w / 2. + 3.,
        rail_y - 1.,
        knob_w - 6.,
        1.4,
        0.,
        Rgba {
            r: 0.14,
            g: 0.08,
            b: 0.05,
            a: 0.55,
        },
    );
    // Embers.
    if playing {
        visual.emit += dt * 28.;
        while visual.emit >= 1. {
            visual.emit -= 1.;
            let offset = (visual.rand() - 0.5) * 10.;
            let vx = (visual.rand() - 0.5) * 34.;
            let vy = -18. - visual.rand() * 34.;
            let life = 0.45 + visual.rand() * 0.7;
            let size = 0.7 + visual.rand() * 1.2;
            visual.spawn(Particle {
                x: play_x + offset,
                y: rail_y - 6.,
                vx,
                vy,
                age: 0.,
                life,
                size,
                kind: 0,
            });
        }
    }
    visual.update_particles(dt, 40., 70);
    for particle in &visual.particles {
        let alpha = (1. - particle.age / particle.life).clamp(0., 1.);
        fill_circle(
            window,
            particle.x,
            particle.y,
            particle.size * (0.5 + alpha * 0.5),
            Rgba {
                r: 1.,
                g: 0.63,
                b: 0.28,
                a: alpha * 0.8,
            },
        );
    }
    if playing {
        let flash = beat_pulse(time) * 0.05 * energy;
        if flash > 0.004 {
            fill_rect(
                window,
                ox,
                oy,
                w,
                h,
                0.,
                Rgba {
                    r: 1.,
                    g: 0.75,
                    b: 0.55,
                    a: flash,
                },
            );
        }
    }
    paint_hover_guide(
        window,
        ox,
        oy,
        w,
        h,
        hover,
        rail_y,
        with_alpha(rgb(0xffc48a), 0.55),
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_vapor_progress(
    window: &mut Window,
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    visual: &mut ProgressVisual,
    ratio: f32,
    dt: f32,
    playing: bool,
    hover: Option<f32>,
    accent: Option<(Rgba, Rgba)>,
) {
    let time = visual.music;
    let play_x = ox + 14. + ratio.clamp(0., 1.) * (w - 28.).max(1.);
    let center_y = oy + h * 0.38;
    let rail_y = oy + h - 11.;
    let pitch = 7.2;
    let count = ((w / pitch) as usize).max(10);
    let energy = visual.energy;
    fill_rect(
        window,
        ox,
        center_y - 0.5,
        w,
        1.,
        0.,
        Rgba {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 0.07,
        },
    );
    if play_x > ox + 4. {
        fill_rect(
            window,
            ox,
            center_y - 26.,
            play_x - ox,
            52.,
            0.,
            Rgba {
                r: 0.40,
                g: 0.88,
                b: 1.,
                a: 0.045,
            },
        );
    }
    let pastel_start = accent
        .map(|value| value.0)
        .unwrap_or_else(|| rgb(0xff7ad9));
    let pastel_mid = accent
        .map(|value| mix(value.0, value.1, 0.5))
        .unwrap_or_else(|| rgb(0xd7a6ff));
    let pastel_end = accent
        .map(|value| value.1)
        .unwrap_or_else(|| rgb(0x66e0ff));
    let bars = visual.bars_for(count);
    for (index, bar) in bars.iter_mut().enumerate() {
        let x = ox + (index as f32 + 0.5) * pitch;
        let value = spectrum(index, time);
        let played = x <= play_x;
        let target = if played {
            ((0.08 + 0.92 * value) * energy).clamp(0.02, 1.)
        } else {
            0.05 + 0.15 * value
        };
        let speed: f32 = if played && target > *bar { 0.003 } else { 0.07 };
        *bar = lerp(*bar, target, 1. - speed.powf(dt));
    }
    let bars = visual.bars.clone();
    let jitter = if (time * 3.1).sin() > 0.985 {
        (time * 61.).sin() * 1.5
    } else {
        0.
    };
    for (index, bar) in bars.iter().enumerate() {
        let x = ox + (index as f32 + 0.5) * pitch + jitter;
        let played = x <= play_x;
        let bar_height = 1.4 + bar * (h * 0.30);
        if played {
            let k = ((x - ox) / (play_x - ox).max(1.)).clamp(0., 1.);
            let color = if k < 0.55 {
                mix(pastel_start, pastel_mid, k / 0.55)
            } else {
                mix(pastel_mid, pastel_end, (k - 0.55) / 0.45)
            };
            fill_rect(
                window,
                x - 3.5,
                center_y - bar_height - 1.5,
                7.,
                bar_height * 2. + 3.,
                4.,
                Rgba {
                    r: 1.,
                    g: 0.75,
                    b: 0.92,
                    a: 0.10,
                },
            );
            fill_rect(
                window,
                x - 2.,
                center_y - bar_height,
                4.,
                bar_height * 2.,
                2.,
                color,
            );
        } else {
            fill_rect(
                window,
                x - 2.,
                center_y - bar_height,
                4.,
                bar_height * 2.,
                2.,
                Rgba {
                    r: 1.,
                    g: 1.,
                    b: 1.,
                    a: 0.22,
                },
            );
        }
    }
    // Tape rail.
    fill_rect(
        window,
        ox,
        rail_y - 3.,
        w,
        6.,
        3.,
        Rgba {
            r: 0.09,
            g: 0.04,
            b: 0.16,
            a: 0.55,
        },
    );
    fill_rect(
        window,
        ox,
        rail_y - 3.,
        (play_x - ox).max(6.),
        6.,
        3.,
        Rgba {
            r: 0.72,
            g: 0.45,
            b: 0.82,
            a: 0.65,
        },
    );
    for index in 0..((w / 30.) as usize) {
        fill_rect(
            window,
            ox + 18. + index as f32 * 30.,
            rail_y - 7.,
            1.,
            4.,
            0.,
            Rgba {
                r: 1.,
                g: 1.,
                b: 1.,
                a: 0.18,
            },
        );
    }
    // VHS tracking slices around the knob.
    for index in 0..3 {
        let offset = (index as f32 - 1.) * 3. + (time * 9. + index as f32).sin() * 1.5;
        let color = if index == 1 { pastel_end } else { pastel_start };
        fill_rect(
            window,
            play_x - 13. + offset,
            rail_y - 8. + index as f32 * 5.,
            26.,
            2.,
            0.,
            with_alpha(color, 0.48),
        );
    }
    // Chrome knob.
    glow(window, play_x, rail_y, 26., pastel_start, 6);
    let knob_w = 26.;
    let knob_h = 18.;
    fill_rect(
        window,
        play_x - knob_w / 2.,
        rail_y - knob_h / 2.,
        knob_w,
        knob_h,
        4.,
        rgb(0xf2d6e6),
    );
    fill_rect(
        window,
        play_x - knob_w / 2.,
        rail_y - knob_h / 2.,
        knob_w,
        knob_h * 0.4,
        4.,
        rgb(0xfff8ee),
    );
    fill_rect(
        window,
        play_x - knob_w / 2.,
        rail_y + knob_h * 0.05,
        knob_w,
        knob_h * 0.45,
        4.,
        rgb(0x8f9ed0),
    );
    fill_rect(
        window,
        play_x - knob_w / 2. + 5.,
        rail_y - 0.5,
        knob_w - 10.,
        1.,
        0.,
        Rgba {
            r: 0.18,
            g: 0.09,
            b: 0.24,
            a: 0.35,
        },
    );
    // Bubbles and stardust.
    if playing {
        visual.emit += dt * 15.;
        while visual.emit >= 1. {
            visual.emit -= 1.;
            let rand_x = visual.rand();
            let vx = (visual.rand() - 0.5) * 6.;
            let vy = -8. - visual.rand() * 16.;
            let life = 0.8 + visual.rand() * 1.0;
            let size = 0.8 + visual.rand() * 1.6;
            let kind = if visual.rand() < 0.16 { 2 } else { 0 };
            visual.spawn(Particle {
                x: ox + rand_x * (play_x - ox).max(1.),
                y: rail_y - 4.,
                vx,
                vy,
                age: 0.,
                life,
                size,
                kind,
            });
        }
    }
    visual.update_particles(dt, 0., 60);
    for particle in &visual.particles {
        let alpha = (1. - particle.age / particle.life).clamp(0., 1.);
        if particle.kind == 2 {
            stroke_line(
                window,
                particle.x - 2.,
                particle.y,
                particle.x + 2.,
                particle.y,
                1.,
                Rgba {
                    r: 1.,
                    g: 0.95,
                    b: 0.85,
                    a: alpha * 0.75,
                },
            );
            stroke_line(
                window,
                particle.x,
                particle.y - 2.,
                particle.x,
                particle.y + 2.,
                1.,
                Rgba {
                    r: 1.,
                    g: 0.95,
                    b: 0.85,
                    a: alpha * 0.75,
                },
            );
        } else {
            fill_circle(
                window,
                particle.x,
                particle.y,
                particle.size * (0.5 + alpha * 0.5),
                Rgba {
                    r: 1.,
                    g: 0.86,
                    b: 0.94,
                    a: alpha * 0.55,
                },
            );
        }
    }
    paint_hover_guide(
        window,
        ox,
        oy,
        w,
        h,
        hover,
        rail_y,
        Rgba {
            r: 1.,
            g: 0.86,
            b: 0.94,
            a: 0.45,
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_hover_guide(
    window: &mut Window,
    ox: f32,
    oy: f32,
    w: f32,
    h: f32,
    hover: Option<f32>,
    dot_y: f32,
    color: Rgba,
) {
    let Some(ratio) = hover else {
        return;
    };
    let x = ox + ratio.clamp(0., 1.) * w;
    fill_rect(window, x - 0.5, oy + 1., 1., h - 2., 0., color);
    fill_circle(window, x, dot_y, 2.2, color);
}

// ---------------------------------------------------------------------------
// Mini progress
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn paint_mini_progress(
    theme: PlayerTheme,
    window: &mut Window,
    bounds: Bounds<Pixels>,
    visual: &mut ProgressVisual,
    ratio: f32,
    dt: f32,
    playing: bool,
    hover: Option<f32>,
    accent: Option<(Rgba, Rgba)>,
) {
    let w = bounds.size.width.as_f32();
    let h = bounds.size.height.as_f32();
    if w < 10. || h < 6. {
        return;
    }
    visual.advance(theme, playing, dt);
    let ox = bounds.origin.x.as_f32();
    let oy = bounds.origin.y.as_f32();
    let inset = match theme {
        PlayerTheme::Ink => 4.,
        PlayerTheme::Cyber => 6.,
        PlayerTheme::Dj => 7.,
        PlayerTheme::Vapor => 9.,
        PlayerTheme::Classic => 3.,
    };
    let play_x = ox + inset + ratio.clamp(0., 1.) * (w - inset * 2.).max(1.);
    let rail_y = oy + h - 4.;
    let time = visual.music;
    match theme {
        PlayerTheme::Ink => {
            stroke_line(
                window,
                ox,
                rail_y,
                ox + w,
                rail_y,
                1.,
                Rgba {
                    r: 0.20,
                    g: 0.17,
                    b: 0.13,
                    a: 0.35,
                },
            );
            let count = ((w / 7.) as usize).max(8);
            let energy = visual.energy;
            let bars = visual.bars_for(count);
            for (index, bar) in bars.iter_mut().enumerate() {
                let x = ox + (index as f32 + 0.5) * (w / count as f32);
                let value = spectrum(index, time);
                let played = x <= play_x;
                let target = if played {
                    ((0.15 + 0.85 * value) * energy).clamp(0.05, 1.)
                } else {
                    0.10 + 0.20 * value
                };
                *bar = lerp(*bar, target, 1. - 0.06_f32.powf(dt));
                let bar_height = 2. + *bar * (h - 7.);
                fill_rect(
                    window,
                    x - 1.5,
                    rail_y - bar_height,
                    3.,
                    bar_height,
                    1.5,
                    if played {
                        Rgba {
                            r: 0.16,
                            g: 0.13,
                            b: 0.09,
                            a: 0.82,
                        }
                    } else {
                        Rgba {
                            r: 0.27,
                            g: 0.23,
                            b: 0.16,
                            a: 0.20,
                        }
                    },
                );
            }
            fill_circle(
                window,
                play_x,
                rail_y - 1.,
                3.2,
                accent.map(|value| value.0).unwrap_or_else(|| rgb(0xa53326)),
            );
            fill_circle(window, play_x, rail_y - 1., 1.1, rgb(0xf6ead0));
        }
        PlayerTheme::Cyber => {
            for index in 0..((w / 8.) as usize) {
                let x = ox + index as f32 * 8.;
                let on = x < play_x;
                fill_rect(
                    window,
                    x,
                    rail_y - 1.5,
                    6.,
                    3.,
                    0.,
                    if on {
                        mix(
                            accent.map(|value| value.0).unwrap_or_else(|| rgb(0x24f0ff)),
                            accent.map(|value| value.1).unwrap_or_else(|| rgb(0xff2bd6)),
                            ((x - ox) / (w).max(1.)).clamp(0., 1.),
                        )
                    } else {
                        Rgba {
                            r: 0.29,
                            g: 0.40,
                            b: 0.63,
                            a: 0.24,
                        }
                    },
                );
            }
            let count = ((w / 6.) as usize).max(10);
            let energy = visual.energy;
            let bars = visual.bars_for(count);
            for (index, bar) in bars.iter_mut().enumerate() {
                let x = ox + (index as f32 + 0.5) * (w / count as f32);
                let value = spectrum(index, time);
                let played = x <= play_x;
                let target = if played {
                    ((0.12 + 0.88 * value) * energy).clamp(0.05, 1.)
                } else {
                    0.05 + 0.12 * value
                };
                *bar = lerp(*bar, target, 1. - 0.05_f32.powf(dt));
                let bar_height = 2. + *bar * (h - 8.);
                fill_rect(
                    window,
                    x - 1.,
                    rail_y - 4. - bar_height,
                    2.,
                    bar_height,
                    0.,
                    if played {
                        mix(
                            accent.map(|value| value.0).unwrap_or_else(|| rgb(0x24f0ff)),
                            accent.map(|value| value.1).unwrap_or_else(|| rgb(0xff2bd6)),
                            ((x - ox) / (play_x - ox).max(1.)).clamp(0., 1.),
                        )
                    } else {
                        Rgba {
                            r: 0.33,
                            g: 0.43,
                            b: 0.67,
                            a: 0.28,
                        }
                    },
                );
            }
            fill_polygon(
                window,
                &[
                    (play_x, rail_y - 6.),
                    (play_x + 3.5, rail_y),
                    (play_x, rail_y + 4.),
                    (play_x - 3.5, rail_y),
                ],
                rgb(0xeaffff),
            );
        }
        PlayerTheme::Dj => {
            let count = ((w / 7.) as usize).max(10);
            let energy = visual.energy;
            let bars = visual.bars_for(count);
            for (index, bar) in bars.iter_mut().enumerate() {
                let x = ox + (index as f32 + 0.5) * (w / count as f32);
                let value = spectrum(index, time);
                let played = x <= play_x;
                let target = if played {
                    ((0.12 + 0.88 * value) * energy).clamp(0.05, 1.)
                } else {
                    0.06 + 0.14 * value
                };
                *bar = lerp(*bar, target, 1. - 0.06_f32.powf(dt));
                let bar_height = 2. + *bar * (h - 7.);
                let color = if played {
                    mix(
                        accent.map(|value| value.0).unwrap_or_else(|| rgb(0xff8a1f)),
                        accent.map(|value| value.1).unwrap_or_else(|| rgb(0xff4d6d)),
                        ((x - ox) / (play_x - ox).max(1.)).clamp(0., 1.),
                    )
                } else {
                    Rgba {
                        r: 1.,
                        g: 0.54,
                        b: 0.12,
                        a: 0.16,
                    }
                };
                if played {
                    fill_rect(
                        window,
                        x - 2.5,
                        rail_y - bar_height - 1.,
                        5.,
                        bar_height + 1.,
                        2.5,
                        Rgba { a: 0.12, ..color },
                    );
                }
                fill_rect(
                    window,
                    x - 1.5,
                    rail_y - bar_height,
                    3.,
                    bar_height,
                    1.5,
                    color,
                );
            }
            fill_rect(
                window,
                ox,
                rail_y - 2.,
                w,
                4.,
                2.,
                Rgba {
                    r: 1.,
                    g: 1.,
                    b: 1.,
                    a: 0.08,
                },
            );
            fill_rect(
                window,
                ox,
                rail_y - 2.,
                (play_x - ox).max(4.),
                4.,
                2.,
                Rgba {
                    r: 0.95,
                    g: 0.45,
                    b: 0.20,
                    a: 0.65,
                },
            );
            fill_rect(
                window,
                play_x - 5.,
                rail_y - 7.,
                10.,
                14.,
                3.,
                rgb(0xe8dccb),
            );
            fill_rect(window, play_x - 3., rail_y - 7., 6., 4., 2., rgb(0xfff8ee));
            fill_circle(window, play_x, rail_y, 1.4, accent.map(|value| value.0).unwrap_or_else(|| rgb(0xff8a1f)));
        }
        PlayerTheme::Vapor => {
            let count = ((w / 7.) as usize).max(10);
            let energy = visual.energy;
            let bars = visual.bars_for(count);
            for (index, bar) in bars.iter_mut().enumerate() {
                let x = ox + (index as f32 + 0.5) * (w / count as f32);
                let value = spectrum(index, time);
                let played = x <= play_x;
                let target = if played {
                    ((0.10 + 0.90 * value) * energy).clamp(0.05, 1.)
                } else {
                    0.05 + 0.12 * value
                };
                *bar = lerp(*bar, target, 1. - 0.06_f32.powf(dt));
                let bar_height = 2. + *bar * (h - 7.);
                let color = if played {
                    mix(
                        accent.map(|value| value.0).unwrap_or_else(|| rgb(0xff7ad9)),
                        accent.map(|value| value.1).unwrap_or_else(|| rgb(0x66e0ff)),
                        ((x - ox) / (play_x - ox).max(1.)).clamp(0., 1.),
                    )
                } else {
                    Rgba {
                        r: 1.,
                        g: 0.85,
                        b: 0.95,
                        a: 0.14,
                    }
                };
                if played {
                    fill_rect(
                        window,
                        x - 2.5,
                        rail_y - bar_height - 1.,
                        5.,
                        bar_height + 1.,
                        2.5,
                        Rgba { a: 0.12, ..color },
                    );
                }
                fill_rect(
                    window,
                    x - 1.5,
                    rail_y - bar_height,
                    3.,
                    bar_height,
                    1.5,
                    color,
                );
            }
            fill_rect(
                window,
                ox,
                rail_y - 2.,
                w,
                4.,
                2.,
                Rgba {
                    r: 0.09,
                    g: 0.04,
                    b: 0.16,
                    a: 0.5,
                },
            );
            fill_rect(
                window,
                ox,
                rail_y - 2.,
                (play_x - ox).max(4.),
                4.,
                2.,
                Rgba {
                    r: 0.82,
                    g: 0.52,
                    b: 0.88,
                    a: 0.7,
                },
            );
            fill_rect(
                window,
                play_x - 7.,
                rail_y - 6.,
                14.,
                12.,
                3.,
                rgb(0xffd7ea),
            );
            fill_rect(window, play_x - 5., rail_y - 6., 10., 4., 2., rgb(0xfff8ee));
            fill_circle(window, play_x, rail_y, 1.2, accent.map(|value| value.0).unwrap_or_else(|| rgb(0xff7ad9)));
        }
        PlayerTheme::Classic => {}
    }
    if let Some(ratio) = hover {
        let x = ox + ratio.clamp(0., 1.) * w;
        fill_rect(
            window,
            x - 0.5,
            oy,
            1.,
            h,
            0.,
            Rgba {
                r: 1.,
                g: 1.,
                b: 1.,
                a: 0.4,
            },
        );
    }
}
