// Rings: every gate sends a ring from the core. The wide stroke goes into the feedback image,
// which the clock pushes outwards; a thin bright edge is drawn over it.

const DRIFT = 1.0;
const FLASH = 0.05;
const BLOOM = 0.9;
const BACKGROUND = vec3f(0.010, 0.011, 0.018);

@vertex
fn vs_trail(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Stroke {
    return ring(v, i, 4.0, 0.35 * scene.step);
}

@vertex
fn vs_sharp(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Stroke {
    return ring(v, i, 2.0, 0.6);
}
