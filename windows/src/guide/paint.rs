//! Shapes, timing curves and effects for the window, drawn the way the Mac
//! app draws them: the glowing backdrop, OTP Bridge's icon building itself,
//! sparkles, a sheen, a burst when a step is done, and confetti at the end.
//! Adapted from the Mac app's GuideEffects.swift and GuideView.swift, which
//! adapt Shelf's (MIT, © 2026 Turki Faisal); see windows/THIRD-PARTY-NOTICES.md.

use std::f32::consts::{PI, TAU};

use egui::epaint::{Mesh, PathShape, RectShape, Shadow};
use egui::{
    pos2, vec2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, Vec2,
};

pub fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub fn rgba(hex: u32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (hex >> 16) as u8,
        (hex >> 8) as u8,
        hex as u8,
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

/// OTP Bridge's colours, and the guide's green and orange, for bursts and confetti.
const CONFETTI: [u32; 7] = [
    0xFFFFFF, 0x6D6FF5, 0x2F5FE8, 0x0A84FF, 0x30D158, 0xFF9F0A, 0xBF5AF2,
];

// Timing curves. Each takes the seconds since it began and gives 0 at the
// start and 1 at the end (a spring may go a little past 1 on the way).

/// A spring like SwiftUI's `.spring(response:dampingFraction:)`.
pub fn spring(t: f32, response: f32, damping: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let w = TAU / response;
    if damping >= 1.0 {
        return 1.0 - (-w * t).exp() * (1.0 + w * t);
    }
    let wd = w * (1.0 - damping * damping).sqrt();
    1.0 - (-damping * w * t).exp() * ((wd * t).cos() + damping * w / wd * (wd * t).sin())
}

/// A CSS-style cubic Bézier timing curve over `duration` seconds.
pub fn bezier(t: f32, duration: f32, (x1, y1, x2, y2): (f32, f32, f32, f32)) -> f32 {
    let x = (t / duration).clamp(0.0, 1.0);
    let curve = |a: f32, b: f32, s: f32| {
        3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3)
    };
    // Find s where the curve's x is `x`, by halving: the curve's x only ever grows.
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (low + high) / 2.0;
        if curve(x1, x2, mid) < x {
            low = mid
        } else {
            high = mid
        }
    }
    curve(y1, y2, (low + high) / 2.0)
}

pub const EASE_IN: (f32, f32, f32, f32) = (0.42, 0.0, 1.0, 1.0);
pub const EASE_OUT: (f32, f32, f32, f32) = (0.0, 0.0, 0.58, 1.0);
pub const EASE_IN_OUT: (f32, f32, f32, f32) = (0.42, 0.0, 0.58, 1.0);

/// Goes from 0 to 1 and back over `period` seconds each way, easing in and out, for ever.
fn back_and_forth(t: f32, period: f32) -> f32 {
    let phase = (t / period).rem_euclid(2.0);
    let one_way = if phase < 1.0 { phase } else { 2.0 - phase };
    bezier(one_way, 1.0, EASE_IN_OUT)
}

fn lerp(a: f32, b: f32, p: f32) -> f32 {
    a + (b - a) * p
}

// Shapes

/// The outline of a rounded rectangle, clockwise on screen.
pub fn rounded_outline(rect: Rect, radius: f32) -> Vec<Pos2> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (pos2(rect.max.x - r, rect.min.y + r), -PI / 2.0),
        (pos2(rect.max.x - r, rect.max.y - r), 0.0),
        (pos2(rect.min.x + r, rect.max.y - r), PI / 2.0),
        (pos2(rect.min.x + r, rect.min.y + r), PI),
    ];
    let mut points = Vec::with_capacity(4 * 9);
    for (centre, start) in corners {
        for i in 0..=8 {
            let a = start + (i as f32 / 8.0) * PI / 2.0;
            points.push(centre + vec2(a.cos(), a.sin()) * r);
        }
    }
    points
}

/// Fills a shape that every point of its outline can see `centre` from (a
/// convex shape, or a star around its middle), with one colour at `centre`
/// and another at the outline.
fn fan(painter: &Painter, centre: Pos2, inner: Color32, outline: &[Pos2], outer: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(centre, inner);
    for &p in outline {
        mesh.colored_vertex(p, outer);
    }
    let n = outline.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
}

/// A circle that fades from the middle out, through the given stops (fraction of the radius, colour).
pub fn radial(painter: &Painter, centre: Pos2, radius: f32, stops: &[(f32, Color32)]) {
    const SEGMENTS: u32 = 64;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(centre, stops[0].1);
    for &(fraction, colour) in &stops[1..] {
        for i in 0..SEGMENTS {
            let a = i as f32 / SEGMENTS as f32 * TAU;
            mesh.colored_vertex(centre + vec2(a.cos(), a.sin()) * radius * fraction, colour);
        }
    }
    for i in 0..SEGMENTS {
        let j = (i + 1) % SEGMENTS;
        mesh.add_triangle(0, 1 + i, 1 + j);
        for ring in 0..(stops.len() as u32 - 2) {
            let (a, b) = (1 + ring * SEGMENTS, 1 + (ring + 1) * SEGMENTS);
            mesh.add_triangle(a + i, b + i, b + j);
            mesh.add_triangle(a + i, b + j, a + j);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Keeps the part of a convex polygon where `low <= (p - origin) · normal <= high`.
fn clip(polygon: &[Pos2], origin: Pos2, normal: Vec2, low: f32, high: f32) -> Vec<Pos2> {
    let mut result = polygon.to_vec();
    for (sign, limit) in [(1.0, low), (-1.0, -high)] {
        let inside = |p: Pos2| sign * (p - origin).dot(normal) >= limit;
        let input = std::mem::take(&mut result);
        for (i, &a) in input.iter().enumerate() {
            let b = input[(i + 1) % input.len()];
            if inside(a) {
                result.push(a);
            }
            if inside(a) != inside(b) {
                let (da, db) = (
                    (a - origin).dot(normal) * sign - limit,
                    (b - origin).dot(normal) * sign - limit,
                );
                result.push(a + (b - a) * (da / (da - db)));
            }
        }
        if result.is_empty() {
            break;
        }
    }
    result
}

/// A band of light across a convex shape: brightest along its middle line,
/// which runs through `middle` tilted by `tilt` radians, and clear at `half_width` from it.
pub fn sheen(
    painter: &Painter,
    outline: &[Pos2],
    middle: Pos2,
    half_width: f32,
    tilt: f32,
    strength: f32,
) {
    if strength <= 0.0 {
        return;
    }
    let normal = vec2(tilt.cos(), tilt.sin());
    let light = |p: Pos2| {
        Color32::WHITE.gamma_multiply(
            strength * (1.0 - ((p - middle).dot(normal).abs() / half_width)).max(0.0),
        )
    };
    for (low, high) in [(-half_width, 0.0), (0.0, half_width)] {
        let part = clip(outline, middle, normal, low, high);
        if part.len() < 3 {
            continue;
        }
        let mut mesh = Mesh::default();
        for &p in &part {
            mesh.colored_vertex(p, light(p));
        }
        for i in 1..part.len() as u32 - 1 {
            mesh.add_triangle(0, i, i + 1);
        }
        painter.add(Shape::mesh(mesh));
    }
}

/// A rounded rectangle, turned by `angle` radians around its middle.
pub fn piece(
    painter: &Painter,
    centre: Pos2,
    size: Vec2,
    radius: f32,
    angle: f32,
    colour: Color32,
) {
    painter.add(
        RectShape::filled(
            Rect::from_center_size(centre, size),
            CornerRadius::from(radius),
            colour,
        )
        .with_angle(angle),
    );
}

/// A four-pointed star.
fn star(painter: &Painter, centre: Pos2, size: f32, angle: f32, colour: Color32) {
    let (r, w) = (size / 2.0, size / 2.0 * 0.22);
    let points: Vec<Pos2> = [
        (0.0, -r),
        (w, -w),
        (r, 0.0),
        (w, w),
        (0.0, r),
        (-w, w),
        (-r, 0.0),
        (-w, -w),
    ]
    .iter()
    .map(|&(x, y)| centre + egui::emath::Rot2::from_angle(angle) * vec2(x, y))
    .collect();
    fan(painter, centre, colour, &points, colour);
}

/// The spinning ring of a step that is running.
pub fn spinner(painter: &Painter, centre: Pos2, radius: f32, t: f32, colour: Color32) {
    let start = t / 0.9 * TAU - PI / 2.0;
    let points: Vec<Pos2> = (0..=28)
        .map(|i| start + i as f32 / 28.0 * 0.7 * TAU)
        .map(|a| centre + vec2(a.cos(), a.sin()) * radius)
        .collect();
    for end in [points[0], points[points.len() - 1]] {
        painter.circle_filled(end, 1.0, colour); // round ends
    }
    painter.add(PathShape::line(points, Stroke::new(2.0, colour)));
}

// Effects

/// Behind the welcome screen: three slow, blurred lights, and a soft spotlight where the pointer is.
pub fn backdrop(painter: &Painter, area: Rect, t: f32, pointer: Option<Pos2>, reduce_motion: bool) {
    let shown = bezier(t, 1.8, EASE_OUT);
    let blobs = [
        (
            0x2F6BFF,
            380.0,
            pos2(100.0, 60.0),
            vec2(70.0, 40.0),
            1.15,
            11.0,
            0.34,
        ),
        (
            0x8B5CF6,
            360.0,
            pos2(690.0, 210.0),
            vec2(-60.0, 50.0),
            0.9,
            13.0,
            0.26,
        ),
        (
            0x06B6D4,
            380.0,
            pos2(420.0, 560.0),
            vec2(40.0, -50.0),
            1.2,
            9.0,
            0.2,
        ),
    ];
    let painter = painter.with_clip_rect(area);
    for (colour, size, at, travel, scale, seconds, opacity) in blobs {
        let drift = if reduce_motion {
            0.0
        } else {
            back_and_forth(t, seconds)
        };
        let centre = area.min + at.to_vec2() + travel * drift;
        // A circle blurred by 80 points: solid in the middle, fading out well past its edge.
        let radius = size / 2.0 * lerp(1.0, scale, drift) + 110.0;
        let alpha = opacity * shown;
        radial(
            &painter,
            centre,
            radius,
            &[
                (0.0, rgba(colour, alpha * 0.9)),
                (0.45, rgba(colour, alpha * 0.7)),
                (1.0, rgba(colour, 0.0)),
            ],
        );
    }
    if let Some(pointer) = pointer {
        radial(
            &painter,
            pointer,
            420.0,
            &[
                (0.0, rgba(0xFFFFFF, 0.06 * shown)),
                (1.0, rgba(0xFFFFFF, 0.0)),
            ],
        );
    }
}

/// The speech bubble of OTP Bridge's icon (companion/web/icon.svg), in its 128-point box: its body,
/// and its tail as points along the curve.
const BUBBLE_BODY: (Pos2, Pos2, f32) = (pos2(22.0, 23.0), pos2(106.0, 88.0), 14.0);

fn bubble_tail() -> Vec<Pos2> {
    // 61,88 → 42.5,104.5, a curve to 39.2,103 (controls 41.2,105.6 and 39.2,104.7), → 39.2,88.
    let (p0, c1, c2, p3) = (
        pos2(42.5, 104.5),
        pos2(41.2, 105.6),
        pos2(39.2, 104.7),
        pos2(39.2, 103.0),
    );
    let mut points = vec![pos2(61.0, 87.0)];
    for i in 0..=6 {
        let s = i as f32 / 6.0;
        let u = 1.0 - s;
        points.push(
            (p0.to_vec2() * u.powi(3)
                + c1.to_vec2() * 3.0 * u * u * s
                + c2.to_vec2() * 3.0 * u * s * s
                + p3.to_vec2() * s.powi(3))
            .to_pos2(),
        );
    }
    points.push(pos2(39.2, 87.0));
    points
}

/// OTP Bridge's icon, built piece by piece: the bubble grows from its tail,
/// then the three dots drop into it, at the moments the intro sound was made
/// for. With `effects` (the welcome screen) a glow blooms behind it, light
/// sweeps across it and sparkles twinkle around it.
pub fn icon_build(
    painter: &Painter,
    origin: Pos2,
    size: f32,
    t: f32,
    effects: bool,
    reduce_motion: bool,
    gradient: &TextureHandle,
) {
    let s = size / 128.0;
    let at = |x: f32, y: f32| origin + vec2(x, y) * s;
    let square = Rect::from_min_size(origin, Vec2::splat(size));
    let radius = 29.0 * s;

    if effects {
        // The glow behind: it blooms as the dots land, then breathes.
        let bloom = spring(t - 0.9, 0.9, 0.7);
        let breathe = if reduce_motion || t < 2.1 {
            0.0
        } else {
            back_and_forth(t - 2.1, 2.0)
        };
        let alpha = bloom.clamp(0.0, 1.0) * lerp(0.75, 0.45, breathe);
        let glow = 228.0 * s / 2.0 * lerp(0.6, 1.0, bloom) + 12.0;
        radial(
            painter,
            square.center(),
            glow,
            &[
                (0.0, rgba(0x468CFF, 0.55 * alpha)),
                (0.5, rgba(0x8B5CF6, 0.25 * alpha)),
                (1.0, rgba(0x8B5CF6, 0.0)),
            ],
        );
    }

    painter.add(
        Shadow {
            offset: [0, (18.0 * s) as i8],
            blur: (40.0 * s) as u8,
            spread: 0,
            color: rgba(0x000000, 0.45),
        }
        .as_shape(square, CornerRadius::from(radius)),
    );
    painter.add(
        RectShape::filled(square, CornerRadius::from(radius), Color32::WHITE).with_texture(
            gradient.id(),
            Rect::from_min_max(pos2(0.25, 0.25), pos2(0.75, 0.75)),
        ),
    );
    painter.rect_stroke(
        square.shrink(0.5),
        CornerRadius::from(radius),
        Stroke::new(1.0, rgba(0xFFFFFF, 0.12)),
        egui::StrokeKind::Middle,
    );

    // The bubble, growing from where its tail meets the body.
    let grow = spring(t - 0.15, 0.5, 0.7);
    if grow > 0.001 {
        let anchor = at(40.0, 100.0);
        let place = |p: Pos2| anchor + (at(p.x, p.y) - anchor) * grow.max(0.001);
        let white = Color32::WHITE.gamma_multiply(grow.clamp(0.0, 1.0));
        let (min, max, r) = BUBBLE_BODY;
        painter.rect_filled(
            Rect::from_min_max(place(min), place(max)),
            CornerRadius::from(r * s * grow),
            white,
        );
        painter.add(PathShape::convex_polygon(
            bubble_tail().into_iter().map(place).collect(),
            white,
            Stroke::NONE,
        ));
    }

    // The three dots, dropping in one after another.
    for (x, delay) in [(43.0, 0.4), (64.0, 0.55), (85.0, 0.7)] {
        let drop = spring(t - delay, 0.5, 0.62);
        if drop > 0.0 {
            let centre = at(x, 48.0 - 22.0 * (1.0 - drop) + 7.5);
            painter.circle_filled(
                centre,
                7.5 * s,
                rgb(0x4A4FE0).gamma_multiply(drop.clamp(0.0, 1.0)),
            );
        }
    }

    if effects && !reduce_motion {
        // Light sweeping across, once.
        let across = bezier(t - 1.25, 0.9, EASE_IN_OUT);
        if t > 1.25 && t < 2.15 {
            let middle = square.center() + vec2(lerp(-120.0, 120.0, across) * s, 0.0);
            sheen(
                painter,
                &rounded_outline(square, radius),
                middle,
                23.0 * s,
                18f32.to_radians(),
                0.45,
            );
        }
        // Sparkles around it: x, y, size, colour, when (after the dots land).
        let k = size / 136.0;
        let spots = [
            (-30.0, 12.0, 14.0, 0xFFFFFF, 1.12),
            (150.0, -8.0, 10.0, 0x8AB4FF, 1.2),
            (162.0, 70.0, 14.0, 0xFFFFFF, 1.28),
            (-38.0, 92.0, 10.0, 0xC4A8FF, 1.34),
            (40.0, -32.0, 8.0, 0xFFFFFF, 1.24),
            (104.0, 150.0, 9.0, 0x8AE9FF, 1.4),
            (-10.0, 150.0, 7.0, 0xFFFFFF, 1.32),
            (148.0, 132.0, 7.0, 0xFFFFFF, 1.16),
        ];
        for (x, y, spark, colour, when) in spots {
            let into = t - when;
            let (scale, turn, alpha) = if into < 0.0 {
                continue;
            } else if into < 0.36 {
                let p = bezier(into, 0.36, EASE_OUT);
                (lerp(0.01, 1.0, p), lerp(0.0, 45.0, p), p)
            } else if into < 0.9 {
                let p = bezier(into - 0.36, 0.54, EASE_IN);
                (lerp(1.0, 0.2, p), lerp(45.0, 90.0, p), 1.0 - p)
            } else {
                continue;
            };
            let centre = origin + vec2(x + spark / 2.0, y + spark / 2.0) * k;
            star(
                painter,
                centre,
                spark * k * scale,
                turn.to_radians(),
                rgb(colour).gamma_multiply(alpha),
            );
        }
    }
}

/// Little pieces flying out from `centre` and fading: a step done.
pub fn burst(
    painter: &Painter,
    centre: Pos2,
    t: f32,
    count: usize,
    distance: f32,
    size: Vec2,
    spin: bool,
) {
    if !(0.0..0.9).contains(&t) {
        return;
    }
    let out = bezier(t, 0.9, (0.15, 0.7, 0.3, 1.0));
    for i in 0..count {
        let angle = i as f32 * TAU / count as f32 + 0.3;
        let reach = distance * (1.0 + (i % 3) as f32 * 0.35);
        let at = centre + vec2(angle.cos() * reach, angle.sin() * reach * 0.8) * out;
        let turn = if spin {
            ((i * 67) % 360) as f32 * out
        } else {
            0.0
        };
        piece(
            painter,
            at,
            size * lerp(1.0, 0.6, out),
            size.x.min(size.y) / 2.5,
            turn.to_radians(),
            rgb(CONFETTI[i % CONFETTI.len()]).gamma_multiply(1.0 - out),
        );
    }
}

/// Little pieces falling over the last screen.
pub fn confetti(painter: &Painter, area: Rect, t: f32) {
    let painter = painter.with_clip_rect(area);
    for i in 0..28usize {
        let duration = 2.4 + (i % 5) as f32 * 0.3;
        let into = t - (i % 7) as f32 * 0.12;
        if into < 0.0 || into > duration {
            continue;
        }
        let fall = bezier(into, duration, (0.3, 0.1, 0.6, 1.0));
        let alpha =
            bezier(into, 0.25, EASE_OUT) * (1.0 - bezier(into - (duration - 0.6), 0.6, EASE_IN));
        let x = 24.0 + ((i * 97) % 712) as f32 + ((i * 37) % 90) as f32 * fall - 45.0 * fall;
        let size = vec2((6 + i % 3) as f32, (9 + (i % 2) * 2) as f32);
        let centre = area.min + vec2(x, lerp(-30.0, 540.0, fall)) + size / 2.0;
        piece(
            &painter,
            centre,
            size,
            2.0,
            (((i * 73) % 540) as f32 * fall).to_radians(),
            rgb(CONFETTI[i % CONFETTI.len()]).gamma_multiply(alpha),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_at_0_and_settle_at_1() {
        assert_eq!(spring(0.0, 0.5, 0.7), 0.0);
        assert!((spring(3.0, 0.5, 0.7) - 1.0).abs() < 0.001);
        assert!(
            spring(0.3, 0.5, 0.62) > 1.0,
            "a bouncy spring goes past the end"
        );
        assert!((spring(3.0, 0.5, 1.0) - 1.0).abs() < 0.001);
        for curve in [EASE_IN, EASE_OUT, EASE_IN_OUT, (0.15, 0.7, 0.3, 1.0)] {
            assert!(bezier(0.0, 1.0, curve).abs() < 0.001);
            assert!((bezier(1.0, 1.0, curve) - 1.0).abs() < 0.001);
        }
        assert!(bezier(0.25, 1.0, EASE_OUT) > bezier(0.25, 1.0, EASE_IN));
    }

    #[test]
    fn a_band_is_clipped_to_the_shape() {
        let square = rounded_outline(Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0)), 10.0);
        let part = clip(&square, pos2(50.0, 50.0), vec2(1.0, 0.0), -10.0, 0.0);
        assert!(
            part.iter().all(|p| (39.99..=50.01).contains(&p.x)),
            "{part:?}"
        );
        assert!(part.iter().any(|p| p.y < 0.01) && part.iter().any(|p| p.y > 99.99));
        assert!(clip(&square, pos2(50.0, 50.0), vec2(1.0, 0.0), 60.0, 70.0).is_empty());
    }
}
