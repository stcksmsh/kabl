// Lines: every held note of a Shape as one line over the whole width, or with every key up the
// note that began last. The trail image stands still and fades, so a line that moves leaves a
// faint veil where it was.

const DRIFT = 0.0;
const FLASH = 0.0;
const BLOOM = 0.35;
const BACKGROUND = vec3f(0.0026, 0.0024, 0.0028);

/// Reach of the halo, in pixels of a 1080 line picture.
const HALO = 52.0;
/// Free part of the height above and below the lanes.
const MARGIN = 0.05;
const CREAM = vec3f(1.0, 0.94, 0.85);
const PINK = vec3f(0.92, 0.20, 0.45);

struct Line {
    /// Middle and height of its lane, in picture heights from the bottom.
    middle: f32,
    height: f32,
    light: f32,
    held: f32,
    points: array<f32, POINTS>,
}

/// Packed by `Lines::input`.
struct Lines {
    count: f32,
    /// Light of the mark that is shown while no line is.
    quiet: f32,
    /// Part of the trail image that is left after 1/60 s.
    keep: f32,
    line: array<Line, LINES>,
}

@group(1) @binding(0) var<storage, read> lines: Lines;

struct Strand {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) i: u32,
}

/// The last point is the first one: the line is a closed ring.
fn point(i: u32, n: u32) -> f32 {
    return lines.line[i].points[n % POINTS];
}

/// Pixels per unit of a point. Lanes overlap a little, so that many voices stay readable.
fn scale(i: u32) -> f32 {
    return 0.46 * pow(lines.line[i].height, 0.7) * scene.size.y;
}

/// Reach of the halo in pixels. It is less in a narrow lane, or the halos of many voices would run
/// together into one fog.
fn halo(i: u32) -> f32 {
    return HALO * min(8.0 * lines.line[i].height, 1.0) * unit();
}

/// Height in pixels from the top. The lanes leave room at the top and the bottom for the outer
/// voices of a chord that is pushed.
fn level(i: u32, y: f32) -> f32 {
    let middle = mix(MARGIN, 1.0 - MARGIN, lines.line[i].middle);
    return (1.0 - middle) * scene.size.y - y * scale(i);
}

/// Value and slope per point, smooth through the points.
fn curve(i: u32, x: f32) -> vec2f {
    let n = u32(x);
    let t = x - f32(n);
    let a = point(i, n + POINTS - 1u);
    let b = point(i, n);
    let c = point(i, n + 1u);
    let d = point(i, n + 2u);
    let k1 = 0.5 * (c - a);
    let k2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
    let k3 = 1.5 * (b - c) + 0.5 * (d - a);
    return vec2f(((k3 * t + k2) * t + k1) * t + b, (3.0 * k3 * t + 2.0 * k2) * t + k1);
}

/// A band around the line that is wide enough for its halo.
fn band(v: u32, i: u32) -> Strand {
    if f32(i) >= lines.count || lines.line[i].light <= 0.0 {
        return Strand(vec4f(2.0, 2.0, 0.0, 1.0), i);
    }
    let n = v / 2u;
    let step = scene.size.x / f32(POINTS);
    var low = 1e9;
    var high = -1e9;
    var steep = 0.0;
    var last = point(i, n + POINTS - 2u);
    for (var k = POINTS - 2u; k <= POINTS + 2u; k++) {
        let y = point(i, n + k);
        low = min(low, y);
        high = max(high, y);
        steep = max(steep, abs(y - last));
        last = y;
    }
    let reach = max(halo(i), 8.0 * unit()) * length(vec2f(1.0, 1.5 * steep * scale(i) / step));
    let y = select(level(i, high) - reach, level(i, low) + reach, v % 2u == 1u);
    return Strand(clip(vec2f(f32(n) * step, y)), i);
}

/// Core and halo of the line at a pixel.
fn light(at: vec2f, i: u32) -> vec2f {
    let step = scene.size.x / f32(POINTS);
    let c = curve(i, at.x / step);
    let slope = c.y * scale(i) / step;
    let d = abs(at.y - level(i, c.x)) / length(vec2f(1.0, slope));
    let far = max(1.0 - d / max(halo(i), 1.0), 0.0);
    let core = d / unit();
    return vec2f(exp(-core * core / 4.0), far * far * far);
}

@vertex
fn vs_trail(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Strand {
    return band(v, i);
}

@fragment
fn fs_veil(s: Strand) -> @location(0) vec4f {
    let core = light(s.clip.xy, s.i).x;
    let gain = 0.8 * lines.line[s.i].light * (1.0 - fade());
    return vec4f(mix(CREAM, PINK, 0.6) * core * gain, 1.0);
}

@vertex
fn vs_sharp(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Strand {
    return band(v, i);
}

@fragment
fn fs_line(s: Strand) -> @location(0) vec4f {
    let l = light(s.clip.xy, s.i) * lines.line[s.i].light;
    return vec4f(CREAM * 2.2 * l.x + PINK * 0.075 * l.y, 1.0);
}

fn fade() -> f32 {
    return pow(lines.keep, scene.step);
}

/// The last trail image, darker.
@fragment
fn fs_fade(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let old = textureLoad(image, vec2u(at.xy), 0).rgb * fade();
    return vec4f(min(old, vec3f(32.0)), 1.0);
}

/// The trail image and the mark: a dim line across the middle. The mark is not in the trail, which
/// is empty after each change of the window's size.
@fragment
fn fs_mark(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let d = (at.y - 0.5 * scene.size.y) / unit();
    let mark = CREAM * 0.08 * lines.quiet * exp(-d * d / 4.0);
    return vec4f(textureLoad(image, vec2u(at.xy), 0).rgb + mark, 1.0);
}
