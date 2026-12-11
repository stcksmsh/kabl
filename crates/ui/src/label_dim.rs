//! Labels vs cables (F2b): text is painted on the face, cables lie on top as one continuous line,
//! and where a cable crosses a text rect its stretch dims so the text reads through.
//!
//! The cable code paints plain strokes and one glow mesh; this pass runs over the shapes it added
//! and rewrites them: a polyline is cut into pieces of (quantised) equal opacity, a mesh has its
//! vertex colours scaled. Only shapes whose bounds meet a text rect are touched.

use egui::epaint::{ColorMode, PathShape, Shape};
use egui::{Color32, Pos2, Rect};

/// Opacity of a cable over the middle of a text rect. Low, so text still reads where a dense
/// patch stacks many cables over one label (Lichen); the cable stays traceable as a faint line.
pub const MIN: f32 = 0.24;
/// Width of the soft edge around a text rect, in px.
pub const FEATHER: f32 = 4.0;
/// Opacity steps between `MIN` and 1 (a polyline piece is one step).
const STEPS: f32 = 4.0;

/// The opacity factor at `p`: `MIN` inside a rect, rising to 1 over `FEATHER` px outside it.
pub fn factor(rects: &[Rect], p: Pos2) -> f32 {
    let d = rects
        .iter()
        .map(|r| r.distance_to_pos(p))
        .fold(f32::MAX, f32::min);
    MIN + (1.0 - MIN) * (d / FEATHER).clamp(0.0, 1.0)
}

fn quantise(f: f32) -> f32 {
    let step = (1.0 - MIN) / STEPS;
    (MIN + step * ((f - MIN) / step).round()).clamp(MIN, 1.0)
}

fn scaled(c: Color32, f: f32) -> Color32 {
    if f >= 1.0 {
        c
    } else {
        c.gamma_multiply(f)
    }
}

/// Dims every shape in `shapes` that crosses one of `rects`.
pub fn dim(shapes: &mut [Shape], rects: &[Rect]) {
    if rects.is_empty() {
        return;
    }
    for s in shapes {
        dim_shape(s, rects);
    }
}

fn dim_shape(s: &mut Shape, rects: &[Rect]) {
    let reach = |bounds: Rect, rects: &[Rect]| -> Vec<Rect> {
        let b = bounds.expand(FEATHER);
        rects.iter().copied().filter(|r| r.intersects(b)).collect()
    };
    match s {
        Shape::Vec(v) => v.iter_mut().for_each(|s| dim_shape(s, rects)),
        Shape::Path(p) if !p.closed => {
            let ColorMode::Solid(col) = p.stroke.color else {
                return;
            };
            let near = reach(Rect::from_points(&p.points).expand(p.stroke.width), rects);
            if near.is_empty() {
                return;
            }
            let pieces = split(&p.points, &near);
            *s = Shape::Vec(
                pieces
                    .into_iter()
                    .map(|(pts, f)| {
                        let mut piece = PathShape::line(pts, p.stroke.clone());
                        piece.stroke.color = ColorMode::Solid(scaled(col, f));
                        Shape::Path(piece)
                    })
                    .collect(),
            );
        }
        Shape::Mesh(m) => {
            let b = Rect::from_points(&m.vertices.iter().map(|v| v.pos).collect::<Vec<_>>());
            let near = reach(b, rects);
            if near.is_empty() {
                return;
            }
            let m = std::sync::Arc::make_mut(m);
            for v in &mut m.vertices {
                v.color = scaled(v.color, factor(&near, v.pos));
            }
        }
        _ => {}
    }
}

/// Cuts `pts` into runs of one quantised opacity. Segments that cross a rect's edge or feather are
/// resampled to about 1.5 px so the feather is smooth; the rest (wholly inside a rect, or clear of
/// every feather) are left whole.
fn split(pts: &[Pos2], near: &[Rect]) -> Vec<(Vec<Pos2>, f32)> {
    let mut out: Vec<(Vec<Pos2>, f32)> = Vec::new();
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let bounds = Rect::from_two_pos(a, b);
        let seg = bounds.expand(FEATHER);
        let inside = near.iter().any(|r| r.contains_rect(bounds));
        let n = if !inside && near.iter().any(|r| r.intersects(seg)) {
            ((b - a).length() / 1.5).ceil().max(1.0) as usize
        } else {
            1
        };
        for k in 0..n {
            let p = a + (b - a) * (k as f32 / n as f32);
            let q = a + (b - a) * ((k + 1) as f32 / n as f32);
            let f = quantise(factor(near, p + (q - p) * 0.5));
            match out.last_mut() {
                Some((run, g)) if (*g - f).abs() < 1e-3 => run.push(q),
                _ => out.push((vec![p, q], f)),
            }
        }
    }
    if out.is_empty() {
        out.push((pts.to_vec(), 1.0));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Stroke};

    fn rect() -> Rect {
        Rect::from_min_size(pos2(40.0, 0.0), vec2(20.0, 10.0))
    }

    #[test]
    fn factor_is_min_inside_one_far_away_and_monotone_between() {
        let r = [rect()];
        assert!((factor(&r, pos2(50.0, 5.0)) - MIN).abs() < 1e-6);
        assert_eq!(factor(&r, pos2(200.0, 5.0)), 1.0);
        let a = factor(&r, pos2(61.0, 5.0));
        let b = factor(&r, pos2(63.0, 5.0));
        assert!(MIN < a && a < b && b < 1.0);
    }

    #[test]
    fn a_line_through_text_keeps_its_ends_and_dims_the_middle() {
        let line = Shape::line(
            vec![pos2(0.0, 5.0), pos2(100.0, 5.0)],
            Stroke::new(3.0, Color32::from_rgb(200, 100, 50)),
        );
        let mut v = vec![line];
        dim(&mut v, &[rect()]);
        let Shape::Vec(pieces) = &v[0] else {
            panic!("not split")
        };
        let alpha_at = |x: f32| {
            pieces.iter().find_map(|s| {
                let Shape::Path(p) = s else { return None };
                let (lo, hi) = (p.points[0].x, p.points.last().unwrap().x);
                let ColorMode::Solid(c) = p.stroke.color else {
                    return None;
                };
                (lo <= x && x <= hi).then_some(c)
            })
        };
        let full = alpha_at(5.0).unwrap();
        let mid = alpha_at(50.0).unwrap();
        assert_eq!(full, Color32::from_rgb(200, 100, 50));
        assert!(mid.r() < 80, "text stretch is dim: {mid:?}");
        // One continuous line: each piece starts where the last ended.
        let ends: Vec<(Pos2, Pos2)> = pieces
            .iter()
            .filter_map(|s| match s {
                Shape::Path(p) => Some((p.points[0], *p.points.last().unwrap())),
                _ => None,
            })
            .collect();
        assert!(ends.windows(2).all(|w| w[0].1 == w[1].0));
        assert_eq!(ends[0].0, pos2(0.0, 5.0));
        assert_eq!(ends.last().unwrap().1, pos2(100.0, 5.0));
    }

    #[test]
    fn a_line_across_a_card_is_one_dim_run_inside_and_cut_only_at_its_edges() {
        let card = Rect::from_min_size(pos2(100.0, 0.0), vec2(400.0, 300.0));
        let pts: Vec<Pos2> = (0..=12).map(|k| pos2(k as f32 * 50.0, 150.0)).collect();
        let line = Shape::line(pts, Stroke::new(3.0, Color32::WHITE));
        let mut v = vec![line];
        dim(&mut v, &[card]);
        let Shape::Vec(pieces) = &v[0] else {
            panic!("not split")
        };
        let runs: Vec<(f32, f32, u8)> = pieces
            .iter()
            .filter_map(|s| match s {
                Shape::Path(p) => match p.stroke.color {
                    ColorMode::Solid(c) => Some((p.points[0].x, p.points.last().unwrap().x, c.a())),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        // Full, a feathered step or few, one dim run over the card, steps, full.
        let dim_runs: Vec<_> = runs.iter().filter(|r| r.2 < 70).collect();
        assert_eq!(dim_runs.len(), 1, "{runs:?}");
        assert!(dim_runs[0].0 <= 100.0 && dim_runs[0].1 >= 500.0, "{runs:?}");
        assert!(runs.len() <= 2 + 2 * (STEPS as usize + 1), "{runs:?}");
        assert_eq!(runs[0].2, 255);
        assert_eq!(runs.last().unwrap().2, 255);
    }

    #[test]
    fn a_line_away_from_text_is_untouched() {
        let line = Shape::line(
            vec![pos2(0.0, 80.0), pos2(100.0, 80.0)],
            Stroke::new(3.0, Color32::RED),
        );
        let mut v = vec![line.clone()];
        dim(&mut v, &[rect()]);
        assert_eq!(v[0], line);
    }
}
