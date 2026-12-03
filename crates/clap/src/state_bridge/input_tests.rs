//! The host's audio input through the exported CLAP callback: only `audio.in` hears it.
use super::*;
use clap_sys::audio_buffer::clap_audio_buffer;
use std::sync::atomic::Ordering;

unsafe extern "C" fn no_events(_: *const clap_input_events) -> u32 {
    0
}
unsafe extern "C" fn no_event(_: *const clap_input_events, _: u32) -> *const clap_event_header {
    ptr::null()
}
unsafe extern "C" fn no_extension(_: *const clap_host, _: *const c_char) -> *const c_void {
    ptr::null()
}
unsafe extern "C" fn ignore(_: *const clap_host) {}

/// Renders 32 blocks of 256 frames through the exported callback with `input` on the host's
/// input port (both channels), after loading `patch` if given; returns the left output.
fn render_with_host_input(
    patch: Option<kabl_core::PatchState>,
    input: impl Fn(usize) -> f32,
) -> Vec<f32> {
    let host = clap_host {
        clap_version: CLAP_VERSION,
        host_data: ptr::null_mut(),
        name: c"test host".as_ptr(),
        vendor: c"kabl".as_ptr(),
        url: c"".as_ptr(),
        version: c"1".as_ptr(),
        get_extension: Some(no_extension),
        request_restart: Some(ignore),
        request_process: Some(ignore),
        request_callback: Some(ignore),
    };
    let in_events = clap_input_events {
        ctx: ptr::null_mut(),
        size: Some(no_events),
        get: Some(no_event),
    };
    let mut rendered = Vec::new();
    unsafe {
        let plugin = create(&FACTORY, &host, descriptor().clap_id().as_ptr());
        assert!(!plugin.is_null());
        let p = &*plugin;
        assert!(p.init.unwrap()(plugin));
        let shared = &(*plugin.cast::<Outer>()).bridge.shared;
        shared.stop.store(true, Ordering::Release);
        if let Some(patch) = patch {
            let mut state = shared.snapshot();
            state.patch = patch;
            // The default lanes point into the default patch.
            for lane in &mut state.lanes {
                lane.target = None;
            }
            shared.load(state).unwrap();
        }
        assert!(p.activate.unwrap()(plugin, 48000.0, 1, 256));
        assert!(p.start_processing.unwrap()(plugin));
        for block in 0..32 {
            let mut il: Vec<f32> = (0..256).map(|i| input(block * 256 + i)).collect();
            let mut ir = il.clone();
            let mut in_channels = [il.as_mut_ptr(), ir.as_mut_ptr()];
            let host_input = clap_audio_buffer {
                data32: in_channels.as_mut_ptr(),
                data64: ptr::null_mut(),
                channel_count: 2,
                latency: 0,
                constant_mask: 0,
            };
            let mut left = [0.0f32; 256];
            let mut right = [0.0f32; 256];
            let mut channels = [left.as_mut_ptr(), right.as_mut_ptr()];
            let mut output = clap_audio_buffer {
                data32: channels.as_mut_ptr(),
                data64: ptr::null_mut(),
                channel_count: 2,
                latency: 0,
                constant_mask: 0,
            };
            let process = clap_process {
                steady_time: (block * 256) as i64,
                frames_count: 256,
                transport: ptr::null(),
                audio_inputs: &host_input,
                audio_outputs: &mut output,
                audio_inputs_count: 1,
                audio_outputs_count: 1,
                in_events: &in_events,
                out_events: ptr::null(),
            };
            assert_ne!(p.process.unwrap()(plugin, &process), CLAP_PROCESS_ERROR);
            rendered.extend_from_slice(&left);
        }
        p.stop_processing.unwrap()(plugin);
        p.deactivate.unwrap()(plugin);
        p.destroy.unwrap()(plugin);
    }
    rendered
}

fn sine(i: usize) -> f32 {
    0.5 * (std::f32::consts::TAU * 440.0 * i as f32 / 48000.0).sin()
}

/// A patch without `audio.in` ignores the host's input: none of it, not even a NaN, reaches
/// the output.
#[test]
fn host_input_is_ignored_by_a_patch_without_audio_in() {
    let out = render_with_host_input(None, |i| if i == 300 { f32::NAN } else { sine(i) });
    assert!(
        out.iter().all(|v| *v == 0.0),
        "host input reached the output"
    );
}

/// A patch with `audio.in` still hears the host's input.
#[test]
fn host_input_reaches_audio_in() {
    let mut e = kabl_ui::PatchEditor::seed_from(&kabl_core::PatchState::default());
    let src = e.add_module("audio.in", kabl_core::Vec2 { x: 24.0, y: 20.0 });
    let dst = e.add_module("out", kabl_core::Vec2 { x: 240.0, y: 20.0 });
    let jack = |id, port: &str| kabl_core::PortRef::Module {
        id,
        port: port.into(),
    };
    e.connect(jack(src, "out"), jack(dst, "in"));
    let out = render_with_host_input(Some(e.state().clone()), sine);
    let peak = out[out.len() - 256..]
        .iter()
        .fold(0.0f32, |m, v| m.max(v.abs()));
    assert!((0.4..=0.6).contains(&peak), "peak {peak}");
}
