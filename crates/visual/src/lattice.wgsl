// Lattice: the pattern as a grid near the bottom. A hit heats its cell and sends a beam to the
// core; hits at the same time are joined in gold.

/// Trails hardly move, so that beams and arcs stay on their cells.
const DRIFT = 0.2;
const FLASH = 0.05;
const BLOOM = 0.9;
const BACKGROUND = vec3f(0.010, 0.011, 0.018);

fn row_height() -> f32 {
    return min(scene.size.y * 0.22 / max(scene.rows, 1.0), 30.0 * unit());
}

fn cell_width() -> f32 {
    return scene.size.x * 0.76 / f32(CELLS);
}

fn cell_at(row: f32, cell: f32) -> vec2f {
    let top = scene.size.y * 0.855 - row_height() * scene.rows;
    return vec2f(scene.size.x * 0.12 + (cell + 0.5) * cell_width(), top + (row + 0.5) * row_height());
}

/// A stroke from `a` to `b`, pulled towards `pull`.
fn curve(v: u32, reach: f32, a: vec2f, pull: vec2f, b: vec2f, width: f32, color: vec3f) -> Stroke {
    let t = along(v) * reach;
    let p = mix(mix(a, pull, t), mix(pull, b, t), t);
    let way = normalize(mix(pull - a, b - pull, t));
    let normal = vec2f(-way.y, way.x);
    return Stroke(clip(p + normal * side(v) * width * unit()), vec2f(side(v), 0.0), color);
}

/// Beams, then arcs, then the rings of the clock and of bank changes.
@vertex
fn vs_trail(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Stroke {
    if i >= 2u * HITS {
        let r = i - 2u * HITS;
        if scene.rings[r].color.w == 1.0 {
            return NOTHING;
        }
        return ring(v, r, 3.0, 0.5 * scene.step);
    }
    let hit = scene.hits[i % HITS];
    if hit.mate.w == 0.0 {
        return NOTHING;
    }
    let start = cell_at(hit.at.x, hit.at.y);
    let fade = exp(-9.0 * hit.at.z) * scene.step;
    if i < HITS {
        let color = scene.colors[u32(hit.at.x) % 4u].rgb;
        let angle = -0.25 * TAU + (start.x - core().x) / scene.size.x * 1.4 + hit.at.w * 0.01;
        let end = core() + vec2f(cos(angle), sin(angle)) * scene.size.y * 0.2;
        let reach = min(0.1 + hit.at.z / 0.12, 1.0);
        return curve(v, reach, start, (start + end) * 0.5, end, 2.5, color * 0.22 * fade);
    }
    if hit.mate.z == 0.0 {
        return NOTHING;
    }
    let to = cell_at(hit.mate.x, hit.mate.y);
    // Two rows usually hit in the same column, so the arc swings out to the side as well.
    let pull = (start + to) * 0.5 + vec2f(cell_width(), -0.25 * abs(to.x - start.x));
    return curve(v, 1.0, start, pull, to, 3.0, vec3f(1.0, 0.85, 0.5) * 0.4 * fade);
}

fn cell_half() -> vec2f {
    return vec2f(cell_width() * 0.34, row_height() * 0.26);
}

/// One cell; `at` is in pixels from its centre.
@vertex
fn vs_sharp(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Stroke {
    let row = i / CELLS;
    let cell = i % CELLS;
    if f32(row) >= scene.rows {
        return NOTHING;
    }
    let heat = scene.heat[i / 4u][i % 4u];
    var level = 0.010 + 0.30 * heat * heat + 0.12 * heat;
    if cell % 4u == 0u {
        level += 0.012;
    }
    if f32(cell) == scene.row[row].x {
        level += 0.05 + 0.10 * min(scene.row[row].y, 1.0);
    }
    let at = vec2f(side(v), side(v / 2u)) * (cell_half() + 2.0);
    let p = cell_at(f32(row), f32(cell)) + at;
    return Stroke(clip(p), at, scene.colors[row % 4u].rgb * level);
}

@fragment
fn fs_cell(s: Stroke) -> @location(0) vec4f {
    let outside = length(max(abs(s.at) - cell_half(), vec2f(0.0)));
    return vec4f(s.color * clamp(1.0 - outside / 2.0, 0.0, 1.0), 1.0);
}
