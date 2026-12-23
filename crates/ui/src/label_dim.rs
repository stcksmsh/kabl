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

/// The rects of `rects` that can change the opacity somewhere in `bounds`. A rect further than
/// `FEATHER` away gives factor 1 there, so leaving it out changes nothing.
fn reach<'a>(bounds: Rect, rects: &'a [Rect]) -> impl Iterator<Item = Rect> + 'a {
    let b = bounds.expand(FEATHER);
    rects.iter().copied().filter(move |r| r.intersects(b))
}

fn dim_shape(s: &mut Shape, rects: &[Rect]) {
    match s {
        Shape::Vec(v) => v.iter_mut().for_each(|s| dim_shape(s, rects)),
        Shape::Path(p) if !p.closed => {
            let ColorMode::Solid(col) = p.stroke.color else {
                return;
            };
            let bounds = Rect::from_points(&p.points).expand(p.stroke.width);
            let near: Vec<Rect> = reach(bounds, rects).collect();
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
            let near: Vec<Rect> = reach(m.calc_bounds(), rects).collect();
            if near.is_empty() {
                return;
            }
            let m = std::sync::Arc::make_mut(m);
            let mut local = Vec::new();
            // Four vertices are one quad of a cable's glow strip.
            for quad in m.vertices.chunks_mut(4) {
                let mut bounds = Rect::NOTHING;
                quad.iter().for_each(|v| bounds.extend_with(v.pos));
                local.clear();
                local.extend(reach(bounds, &near));
                for v in quad {
                    v.color = scaled(v.color, factor(&local, v.pos));
                }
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
    let mut local = Vec::new();
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let bounds = Rect::from_two_pos(a, b);
        local.clear();
        local.extend(reach(bounds, near));
        let inside = local.iter().any(|r| r.contains_rect(bounds));
        let n = if !inside && !local.is_empty() {
            ((b - a).length() / 1.5).ceil().max(1.0) as usize
        } else {
            1
        };
        for k in 0..n {
            let p = a + (b - a) * (k as f32 / n as f32);
            let q = a + (b - a) * ((k + 1) as f32 / n as f32);
            let f = quantise(factor(&local, p + (q - p) * 0.5));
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

    /// `dim` before it left out the rects that cannot reach a segment: every sample is tested
    /// against every rect near the whole shape.
    fn dim_against_all(s: &mut Shape, rects: &[Rect]) {
        let reach = |b: Rect| -> Vec<Rect> {
            let b = b.expand(FEATHER);
            rects.iter().copied().filter(|r| r.intersects(b)).collect()
        };
        match s {
            Shape::Path(p) => {
                let ColorMode::Solid(col) = p.stroke.color else {
                    unreachable!()
                };
                let near = reach(Rect::from_points(&p.points).expand(p.stroke.width));
                if near.is_empty() {
                    return;
                }
                let piece = |(pts, f)| {
                    let mut piece = PathShape::line(pts, p.stroke.clone());
                    piece.stroke.color = ColorMode::Solid(scaled(col, f));
                    Shape::Path(piece)
                };
                let pieces = split_against_all(&p.points, &near);
                *s = Shape::Vec(pieces.into_iter().map(piece).collect());
            }
            Shape::Mesh(m) => {
                let near = reach(m.calc_bounds());
                for v in &mut std::sync::Arc::make_mut(m).vertices {
                    v.color = scaled(v.color, factor(&near, v.pos));
                }
            }
            _ => unreachable!(),
        }
    }

    fn split_against_all(pts: &[Pos2], near: &[Rect]) -> Vec<(Vec<Pos2>, f32)> {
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

    /// Dims `pts` as a stroke and as a glow strip, and checks both against `dim_against_all`.
    /// Whether the rects changed the strip, so a caller can tell that the case dims something.
    fn same_as_against_all(pts: &[Pos2], rects: &[Rect], width: f32) -> bool {
        let col = Color32::from_rgba_unmultiplied(220, 130, 60, 230);
        let mut strip = egui::Mesh::default();
        for p in pts {
            strip.colored_vertex(*p - vec2(0.0, width), col);
            strip.colored_vertex(*p + vec2(0.0, width), col);
        }
        let line = Shape::Path(PathShape::line(pts.to_vec(), Stroke::new(width, col)));
        let strip = Shape::mesh(strip);
        let check = |shape: &Shape| {
            let (mut got, mut want) = (shape.clone(), shape.clone());
            dim(std::slice::from_mut(&mut got), rects);
            dim_against_all(&mut want, rects);
            assert_eq!(got, want, "path {pts:?} over {rects:?}");
            want != *shape
        };
        check(&line);
        check(&strip)
    }

    #[test]
    fn leaving_out_rects_beyond_the_feather_changes_nothing() {
        let mut seed = 0x9e37_79b9_u32;
        let mut rnd = |lo: f32, hi: f32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            lo + (hi - lo) * (seed >> 8) as f32 / (1 << 24) as f32
        };
        let mut dimmed = 0;
        for case in 0..400 {
            let mut at = pos2(rnd(0.0, 300.0), rnd(0.0, 300.0));
            let mut pts = vec![at];
            for _ in 0..rnd(1.0, 30.0) as usize {
                // About every eighth step stays in place: two points at the same spot.
                if rnd(0.0, 8.0) >= 1.0 {
                    at += vec2(rnd(-20.0, 40.0), rnd(-30.0, 30.0));
                }
                pts.push(at);
            }
            let mut rects: Vec<Rect> = (0..case % 14)
                .map(|_| {
                    let size = vec2(rnd(2.0, 120.0), rnd(2.0, 60.0));
                    Rect::from_min_size(pos2(rnd(-50.0, 600.0), rnd(-100.0, 400.0)), size)
                })
                .collect();
            // One more rect, about a feather's width from the path.
            let p = pts[pts.len() / 2] + vec2(rnd(0.0, 2.0 * FEATHER), rnd(0.0, 2.0 * FEATHER));
            rects.push(Rect::from_min_size(p, vec2(30.0, 12.0)));
            dimmed += usize::from(same_as_against_all(&pts, &rects, rnd(1.0, 20.0)));
        }
        assert!(dimmed > 200, "only {dimmed} strips were dimmed");
    }

    #[test]
    fn edge_cases_dim_as_against_every_rect() {
        let line = [pos2(0.0, 50.0), pos2(60.0, 50.0), pos2(120.0, 50.0)];
        // The soft edge touches the segment exactly, just reaches it, and just does not.
        for gap in [FEATHER, FEATHER - 0.01, FEATHER - 0.4, FEATHER + 0.01] {
            let below = Rect::from_min_size(pos2(70.0, 50.0 + gap), vec2(20.0, 10.0));
            same_as_against_all(&line, &[below], 1.0);
        }
        // A segment wholly inside one rect while another overlaps it.
        let card = Rect::from_min_size(pos2(-10.0, 0.0), vec2(80.0, 100.0));
        let label = Rect::from_min_size(pos2(20.0, 45.0), vec2(15.0, 10.0));
        assert!(same_as_against_all(&line, &[card, label], 3.0));
        // Two points at one place, one point, and no rects.
        assert!(same_as_against_all(&[line[0]; 2], &[card], 3.0));
        assert!(same_as_against_all(&[line[0]], &[card], 3.0));
        assert!(!same_as_against_all(&line, &[], 3.0));
    }

    /// Paints `shapes` as triangles, clipped to `canvas`: one premultiplied colour per pixel.
    /// Textures are left out; the dim pass changes vertex colours only.
    fn raster(ctx: &egui::Context, shapes: Vec<Shape>, canvas: Rect) -> Vec<[f32; 4]> {
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        let mut out = vec![[0.0f32; 4]; w * h];
        let clipped = shapes
            .into_iter()
            .map(|shape| egui::epaint::ClippedShape {
                clip_rect: canvas,
                shape,
            })
            .collect();
        for prim in ctx.tessellate(clipped, 1.0) {
            let egui::epaint::Primitive::Mesh(mesh) = prim.primitive else {
                continue;
            };
            for tri in mesh.indices.chunks(3) {
                let mut v = [0, 1, 2].map(|k| {
                    let v = mesh.vertices[tri[k] as usize];
                    let p = v.pos - canvas.min;
                    ((p.x as f64, p.y as f64), v.color.to_array())
                });
                let edge = |a: (f64, f64), b: (f64, f64), p: (f64, f64)| {
                    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
                };
                let mut area = edge(v[0].0, v[1].0, v[2].0);
                if area == 0.0 {
                    continue;
                }
                if area < 0.0 {
                    v.swap(1, 2);
                    area = -area;
                }
                let span = |c: [f64; 3], max: usize| {
                    let lo = c.iter().copied().fold(f64::MAX, f64::min).max(0.0);
                    let hi = c.iter().copied().fold(0.0, f64::max).ceil();
                    lo as usize..(hi as usize).min(max)
                };
                for y in span(v.map(|v| v.0 .1), h) {
                    for x in span(v.map(|v| v.0 .0), w) {
                        let p = (x as f64 + 0.5, y as f64 + 0.5);
                        // A pixel on an edge belongs to one of the two triangles that share it.
                        let part = |i: usize, j: usize| {
                            let (a, b) = (v[i].0, v[j].0);
                            let e = edge(a, b, p);
                            let owns = b.1 < a.1 || (b.1 == a.1 && b.0 > a.0);
                            (e > 0.0 || (e == 0.0 && owns)).then_some((e / area) as f32)
                        };
                        let (Some(a), Some(b), Some(c)) = (part(1, 2), part(2, 0), part(0, 1))
                        else {
                            continue;
                        };
                        let src: [f32; 4] = std::array::from_fn(|k| {
                            a * v[0].1[k] as f32 + b * v[1].1[k] as f32 + c * v[2].1[k] as f32
                        });
                        let dst = &mut out[y * w + x];
                        for k in 0..4 {
                            dst[k] = src[k] + dst[k] * (1.0 - src[3] / 255.0);
                        }
                    }
                }
            }
        }
        out
    }

    /// Skipping what lies outside the canvas changes no pixel inside it: the same cables over the
    /// text and cards of a real rack that runs past the canvas, dimmed with and without the skip.
    #[test]
    fn dimming_only_what_the_canvas_shows_paints_the_same() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/estuary");
        let mut editor = crate::PatchEditor::from_log(kabl_core::load(&dir).expect("load patch"));
        let mut ui = crate::UiState::default();
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(900.0, 620.0));
        let pass = |frame: u8| {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(screen),
                time: Some(f64::from(frame) / 60.0),
                ..Default::default()
            });
            egui::Ui::new(
                ctx.clone(),
                egui::Id::new("root"),
                egui::UiBuilder::new().max_rect(screen),
            )
        };
        for frame in 0..2 {
            let mut root = pass(frame);
            crate::show(&mut editor, &mut ui, &mut root);
            drop(ctx.end_pass());
        }
        ui.zoom = 0.8;
        ui.pan = vec2(-500.0, -150.0);
        let mut root = pass(2);
        crate::show(&mut editor, &mut ui, &mut root);

        let canvas = ui.canvas;
        assert_eq!(canvas.min, canvas.min.round());
        for rects in [&ui.body_rects, &ui.text_rects] {
            assert!(rects.iter().any(|r| canvas.contains_rect(*r)));
            assert!(rects.iter().any(|r| !canvas.intersects(*r)));
        }
        // Labels just outside each edge, and one across it.
        let (c, wide, tall) = (canvas.center(), vec2(90.0, 14.0), vec2(14.0, 60.0));
        let labels = [
            Rect::from_center_size(pos2(c.x, canvas.top() - 8.0), wide),
            Rect::from_center_size(pos2(c.x, canvas.bottom() + 9.0), wide),
            Rect::from_center_size(pos2(canvas.left() - 9.0, c.y), tall),
            Rect::from_center_size(pos2(canvas.right() + 8.0, c.y), tall),
            Rect::from_center_size(pos2(canvas.right(), c.y - 120.0), wide),
        ];
        ui.text_rects.extend(labels);

        // Cables between cards all over the rack, one along each edge, and one that crosses the
        // canvas with both ends far outside.
        let at: Vec<_> = ui.body_rects.iter().map(|r| r.center()).collect();
        let mut ends: Vec<_> = (0..at.len())
            .step_by(5)
            .map(|i| (at[i], at[(i * 7 + 11) % at.len()]))
            .collect();
        for (r, half) in labels[..4].iter().zip([
            vec2(300.0, 0.0),
            vec2(300.0, 0.0),
            vec2(0.0, 200.0),
            vec2(0.0, 200.0),
        ]) {
            ends.push((r.center() - half, r.center() + half));
        }
        ends.push((
            canvas.left_top() - vec2(900.0, 300.0),
            canvas.right_bottom() + vec2(700.0, 200.0),
        ));

        // One so long that its glow runs on from a vertex far outside, where it crosses a label.
        let (a, b) = (c - vec2(5000.0, 0.0), c + vec2(5000.0, 0.0));
        let far = crate::cable_look::points(a, b, 0.8, 0.0)
            .into_iter()
            .find(|p| p.x > canvas.right())
            .expect("a vertex right of the canvas");
        assert!(far.x > canvas.right() + crate::DIM_MARGIN + wide.x);
        ui.text_rects.push(Rect::from_center_size(far, wide));
        ends.push((a, b));

        let painter = root.painter_at(canvas);
        let layer = painter.layer_id();
        let style = ui.style.clone();
        let mut dimmed = |reach: Rect| {
            let start = crate::shape_idx(&root, layer);
            ui.cable_spans.clear();
            for &(a, b) in &ends {
                let from = crate::shape_idx(&root, layer);
                let pts = crate::cable_look::points(a, b, 0.8, 0.0);
                let col = Color32::from_rgb(200, 120, 40);
                crate::cable_life::paint_glow(&painter, &pts, 40.0, col, 0.8, 2.6);
                painter.add(Shape::line(
                    pts.clone(),
                    Stroke::new(30.0, col.gamma_multiply(0.3)),
                ));
                crate::cable_look::paint(
                    &painter,
                    &mut Vec::new(),
                    &style,
                    &pts,
                    col,
                    6.0,
                    0.9,
                    0.5,
                    false,
                    1.0,
                    0.8,
                    false,
                );
                let to = crate::shape_idx(&root, layer);
                ui.cable_spans.push((from..to, [a, b]));
            }
            let end = crate::shape_idx(&root, layer);
            crate::dim_cables(&ui, &root, layer, start..end, reach);
            ctx.graphics(|g| {
                let all = g.get(layer).expect("rack layer").all_entries();
                all.skip(start)
                    .map(|cs| cs.shape.clone())
                    .collect::<Vec<_>>()
            })
        };
        let (skipped, whole) = (dimmed(canvas), dimmed(Rect::EVERYTHING));
        assert_ne!(skipped, whole, "nothing was skipped");
        drop(ctx.end_pass());

        let (a, b) = (raster(&ctx, skipped, canvas), raster(&ctx, whole, canvas));
        assert!(b.iter().filter(|c| c[3] > 0.0).count() > 50_000);
        // Under half a colour level: a long segment may be cut at other points in between.
        let bad: Vec<usize> = (0..a.len())
            .filter(|&i| (0..4).any(|k| (a[i][k] - b[i][k]).abs() > 0.5))
            .collect();
        assert!(
            bad.is_empty(),
            "{} pixels differ, first at index {}: {:?}, unskipped {:?}",
            bad.len(),
            bad[0],
            a[bad[0]],
            b[bad[0]]
        );
    }
}
