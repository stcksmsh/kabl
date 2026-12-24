//! The audio output: device and config choice, the queues to and from the callback.

use super::*;
use basedrop::Collector;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use kabl_core::{ModuleId, PatchState};
use kabl_engine::timeline::Timeline;

use kabl_engine::facetap::FaceReport;
use kabl_engine::patch_engine::PatchEngine;
use kabl_engine::probe::ProbeReport;
use kabl_engine::runtime::{Feedback, ToAudio};
use kabl_modules::builtins::{DelayLock, LfoSync};
use kabl_standalone::{RingBuffer, DEFAULT_VOICE_COUNT};
use kabl_ui::control::{self, Delivery};
use kabl_ui::first_run::devices::{pick, Choice, Pick};
use kabl_ui::record;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Arc;

/// (sequencer, step, playing bank, queued bank).
pub(crate) type SeqReport = (ModuleId, usize, usize, Option<usize>);
/// Param, value, target, progress of a param a morph drives.
pub(crate) type MorphReport = (kabl_engine::runtime::RuntimeTarget, f32, f32, f32);

/// Face reports that wait for the UI: more than 100 ms of them with a Shape in view, which makes
/// two in each 25 ms. The callback drops the newest one when they do not fit.
pub(crate) const FACE_QUEUE: usize = 16;

/// Owns everything audio-related: the swap queue's producer, the stream, the MIDI connection,
/// and the `basedrop` collector that frees retired graphs. Lives inside `App`.
pub(crate) struct AudioHost {
    /// Dropped first (fields drop in declaration order): the audio thread stops before the
    /// queues it feeds are torn down.
    pub(crate) _stream: Option<cpal::Stream>,
    /// Dropped after the stream, whose engine feeds it: the picture ends with its input.
    #[cfg(feature = "av")]
    pub(crate) picture: Option<av::Picture>,
    /// The `--input` device, if asked for and open; dropped with the output stream.
    pub(crate) _input: Option<cpal::Stream>,
    /// The input device vanished while playing (its error callback fired).
    pub(crate) input_lost: Option<Arc<AtomicBool>>,
    pub(crate) gate: Arc<AtomicU64>,
    pub(crate) sample_rate: f32,
    pub(crate) settings: String,
    pub(crate) collector: Collector,
    pub(crate) status: String,
    /// Each sequencer's playing step, playing bank and queued bank, published by the audio
    /// callback.
    pub(crate) steps_rx: Option<rtrb::Consumer<SeqReport>>,
    /// Each clock's run state, published by the audio callback.
    pub(crate) clocks_rx: Option<rtrb::Consumer<(ModuleId, bool, f64)>>,
    /// Each LFO's sync state, published by the audio callback.
    pub(crate) lfos_rx: Option<rtrb::Consumer<(ModuleId, LfoSync)>>,
    pub(crate) morphs_rx: Option<rtrb::Consumer<MorphReport>>,
    /// Each delay's lock state and target time, published by the audio callback.
    pub(crate) delays_rx: Option<rtrb::Consumer<(ModuleId, DelayLock, f32)>>,
    pub(crate) recorder: Option<record::Recorder>,
    pub(crate) timing: Option<Arc<CallbackTiming>>,
    /// Selected-signal measurements from the audio callback (D03).
    pub(crate) probe_rx: Option<rtrb::Consumer<ProbeReport>>,
    pub(crate) face_rx: Option<rtrb::Consumer<FaceReport>>,
    /// Stream errors except bare xruns, moved out of the error callback unformatted (it runs
    /// on the audio thread); logged here. Declared after `_stream` so the stream (and the
    /// producer in its error callback) goes first on teardown: queued errors are then freed
    /// here, with this consumer, not on the exiting audio thread.
    pub(crate) faults_rx: Option<rtrb::Consumer<cpal::Error>>,
    /// Revisions the callback applied and when (`KABL_LATENCY_FILE` only).
    pub(crate) applied_rx: Option<rtrb::Consumer<(u64, f64)>>,
    /// The Sounds scene's preview player, handed to the UI state once (`None` when offline).
    pub(crate) preview: Option<kabl_ui::sound_preview::Player>,
    /// The ASIO outputs listed when this host started (`asio_outputs`).
    pub(crate) asio: Vec<(usize, String)>,
    /// The ASIO output this host tried and could not open (missing, or its stream failed to
    /// build or start), as opposed to refusing the asked rate or the patch failing to compile.
    /// It names the request it was opened for, so a later pick is not blamed for it.
    pub(crate) asio_open_failed: Option<(usize, String)>,
}

#[derive(Clone)]
pub(crate) struct AudioRequest {
    pub(crate) rate: Option<u32>,
    pub(crate) frames: Option<u32>,
    pub(crate) realtime: bool,
    /// Exact enumerated output, with its name checked again before opening.
    pub(crate) device: Option<(usize, String)>,
    /// Open the default audio input for `audio.in` modules (`--input`).
    pub(crate) input: bool,
}

/// The system host's outputs (WASAPI on Windows, the default there unless the user picks an
/// ASIO output).
pub(crate) fn output_names() -> Vec<(usize, String)> {
    host_outputs(&cpal::default_host())
}

fn host_outputs(host: &cpal::Host) -> Vec<(usize, String)> {
    host.output_devices()
        .map(|ds| {
            ds.enumerate()
                .filter_map(|(i, d)| d.description().ok().map(|x| (i, x.name().to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// ASIO outputs are listed after the system host's under this prefix, so the dropdown and the
/// remembered choice keep their `(index, name)` shape and the name says which host opens it.
const ASIO_PREFIX: &str = "ASIO: ";

#[cfg(all(windows, feature = "asio"))]
fn asio_host() -> Option<cpal::Host> {
    cpal::host_from_id(cpal::HostId::Asio).ok()
}

#[cfg(not(all(windows, feature = "asio")))]
fn asio_host() -> Option<cpal::Host> {
    None
}

/// The ASIO outputs, named with [`ASIO_PREFIX`]; none without ASIO drivers or the `asio`
/// feature. Listing loads each driver in turn, so it runs when a stream starts, not on the
/// UI's periodic rescan.
pub(crate) fn asio_outputs() -> Vec<(usize, String)> {
    asio_listed(asio_host().map(|h| host_outputs(&h)).unwrap_or_default())
}

fn asio_listed(outputs: Vec<(usize, String)>) -> Vec<(usize, String)> {
    outputs
        .into_iter()
        .map(|(i, n)| (i, format!("{ASIO_PREFIX}{n}")))
        .collect()
}

/// The driver name of a listed ASIO output; `None` for a system-host output.
pub(crate) fn asio_name(listed: &str) -> Option<&str> {
    listed.strip_prefix(ASIO_PREFIX)
}

/// The ASIO driver to open for a chosen output, unless the system host lists it under that
/// exact index and name (a system output can itself be named like an ASIO entry).
fn asio_driver(name: &str, on_system: bool) -> Option<&str> {
    asio_name(name).filter(|_| !on_system)
}

/// When the ASIO output tried for `device` did not open: the output chosen before it, taken
/// once so a failing fallback does not loop, and why. A failure left from an earlier
/// request, a refused rate or a patch that does not compile never falls back.
pub(crate) fn asio_fallback(
    audio: &AudioHost,
    device: &Option<(usize, String)>,
    previous: &mut Option<Option<(usize, String)>>,
) -> Option<(Option<(usize, String)>, String)> {
    let failed = audio.asio_open_failed.as_ref()?;
    if Some(failed) != device.as_ref() {
        return None;
    }
    let why = format!("{} did not open ({})", failed.1, audio.status);
    Some((previous.take()?, why))
}

/// The output to open at launch for the remembered choice (`None`: the system default), and
/// the remembered name when it is not among `outputs`: the default opens then, and the name
/// stays remembered until the user picks another.
pub(crate) fn remembered_output(
    remembered: &Choice,
    outputs: &[(usize, String)],
) -> (Option<(usize, String)>, Option<String>) {
    let names: Vec<String> = outputs.iter().map(|(_, n)| n.clone()).collect();
    match (pick(remembered, &names), remembered) {
        (Pick::Listed(i), _) => (Some(outputs[i].clone()), None),
        (Pick::Default { missing: true }, Choice::Named(n)) => (None, Some(n.clone())),
        _ => (None, None),
    }
}

impl AudioHost {
    pub(crate) fn offline(collector: Collector, status: String) -> Self {
        AudioHost {
            gate: Arc::new(AtomicU64::new(0)),
            sample_rate: 48000.0,
            settings: String::new(),
            collector,
            status,
            steps_rx: None,
            clocks_rx: None,
            delays_rx: None,
            lfos_rx: None,
            morphs_rx: None,
            recorder: None,
            timing: None,
            probe_rx: None,
            face_rx: None,
            faults_rx: None,
            applied_rx: None,
            preview: None,
            _stream: None,
            #[cfg(feature = "av")]
            picture: None,
            _input: None,
            input_lost: None,
            asio: Vec::new(),
            asio_open_failed: None,
        }
    }

    fn offline_with(collector: Collector, status: String, asio: Vec<(usize, String)>) -> Self {
        AudioHost {
            asio,
            ..Self::offline(collector, status)
        }
    }

    /// The control side for an offline host: nothing is sent.
    pub(crate) fn offline_delivery(&self, patch: &PatchState) -> Delivery {
        Delivery::new(
            None,
            self.collector.handle(),
            Arc::new(Feedback::default()),
            self.sample_rate,
            DEFAULT_VOICE_COUNT,
            Some(patch),
        )
    }

    /// `rate`/`frames`: a sample rate and a fixed callback size to ask the device for.
    /// Returns the host and the control side of its queues.
    pub(crate) fn start(
        patch: &PatchState,
        notes: rtrb::Consumer<Note>,
        keys: Arc<AtomicU64>,
        request: &AudioRequest,
        restarting: bool,
        peaks: Arc<record::PeakTap>,
    ) -> (Self, Delivery) {
        let (rate, frames, realtime) = (request.rate, request.frames, request.realtime);
        let midi_consumer = notes;
        let collector = Collector::new();
        let handle = collector.handle();

        // Startup lists ASIO itself (to find the remembered output) before opening any stream.
        let asio = if restarting {
            asio_outputs()
        } else {
            Vec::new()
        };
        let host = cpal::default_host();
        let system = request.device.as_ref().and_then(|(index, name)| {
            host.output_devices()
                .ok()?
                .nth(*index)
                .filter(|d| d.description().is_ok_and(|desc| desc.name() == name))
        });
        let on_asio = (request.device.as_ref()).and_then(|(_, n)| asio_driver(n, system.is_some()));
        let backend = on_asio.map_or_else(|| format!("{:?}", host.id()), |_| "Asio".into());
        log::info!(target: "audio", "backend={backend} requested rate={rate:?} frames={frames:?} rt={realtime}");
        let device = match (&request.device, on_asio) {
            // By name: listing ASIO skips drivers that fail to load, so indices shift.
            (_, Some(driver)) => asio_host().and_then(|h| {
                h.output_devices()
                    .ok()?
                    .find(|d| d.description().is_ok_and(|desc| desc.name() == driver))
            }),
            (Some(_), None) => system,
            (None, _) => host.default_output_device(),
        };
        let asio_tried = on_asio.and(request.device.clone());
        let Some(device) = device else {
            log::warn!(target: "audio", "no output device: editing only, no playback");
            let mut a = Self::offline_with(
                collector,
                match &request.device {
                    Some((_, name)) => {
                        format!("output \"{name}\" unavailable; choose another output or Retry")
                    }
                    None => "no default audio output; choose an output or Retry".into(),
                },
                asio,
            );
            a.asio_open_failed = asio_tried;
            let d = a.offline_delivery(patch);
            return (a, d);
        };
        // ASIO plays the driver's native format only (often i32): the callback renders f32
        // and `build_converted` converts.
        let playable = |f: cpal::SampleFormat| {
            f == cpal::SampleFormat::F32
                || (on_asio.is_some()
                    && matches!(
                        f,
                        cpal::SampleFormat::I16 | cpal::SampleFormat::I32 | cpal::SampleFormat::F64
                    ))
        };
        // Stereo first: the first matching config can be a mono one, which would fold the mix.
        let f32_at = |r: u32| {
            device
                .supported_output_configs()
                .ok()?
                .filter(|c| playable(c.sample_format()))
                .filter_map(|c| c.try_with_sample_rate(r))
                .max_by_key(|c| (c.channels() == 2, c.channels()))
        };
        // An ASIO default config has every output channel: stereo at the driver's current
        // rate instead (some drivers report 0 Hz until a stream runs).
        let rate = match rate {
            None if on_asio.is_some() => device
                .default_output_config()
                .ok()
                .map(|c| c.sample_rate())
                .filter(|&r| r > 0)
                .or(Some(48000)),
            r => r,
        };
        let config = match rate {
            Some(r) => f32_at(r),
            None => device
                .default_output_config()
                .ok()
                .filter(|c| c.sample_format() == cpal::SampleFormat::F32),
        };
        let Some(config) = config else {
            log::warn!(target: "audio", "no usable f32 output config (rate {rate:?}): no playback");
            let a = Self::offline_with(
                collector,
                format!(
                    "no usable f32 audio output config{} -- editing works, playback won't",
                    rate.map_or(String::new(), |r| format!(" at {r} Hz"))
                ),
                asio,
            );
            let d = a.offline_delivery(patch);
            return (a, d);
        };
        let mut stream_config = config.config();
        if let Some(n) = frames {
            stream_config.buffer_size = cpal::BufferSize::Fixed(n);
        }

        let sample_rate = config.sample_rate() as f32;
        // Startup and every device change: code-module budgets follow the new period and machine.
        kabl_modules::code::host::device_changed(sample_rate, kabl_engine::graph::BLOCK as u32);
        let channels = config.channels() as usize;
        let timing = Arc::new(CallbackTiming::default());
        let t_err = timing.clone();
        let fault = if restarting {
            None
        } else {
            std::env::var("KABL_AUDIO_FAULT").ok()
        };
        let fault_after = std::env::var("KABL_AUDIO_FAULT_AFTER")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(30);

        // The first `deliver` compiles the parts and kits. For a preset that fails then,
        // `advance_start` names the error and mutes the output until Retry.
        let song = &kabl_ui::library::without_presets(patch);
        let mut engine = match PatchEngine::new(&handle, song, sample_rate, DEFAULT_VOICE_COUNT) {
            Ok(e) => e,
            Err(err) => {
                log::error!(target: "audio", "startup patch failed to compile: {err}");
                let a =
                    Self::offline_with(collector, format!("patch failed to compile: {err}"), asio);
                // Nothing plays: the next edit compiles from scratch.
                let mut d = a.offline_delivery(patch);
                d.compile_error = Some(err.to_string());
                return (a, d);
            }
        };
        for n in kabl_modules::code::host::active_scope().take_notes() {
            log::warn!(target: "app", "{n}");
        }
        engine.active_mut().generation = 1;
        engine.active_mut().rev = 1;
        let (probe_tx, probe_rx) = rtrb::RingBuffer::<ProbeReport>::new(8);
        let (face_tx, face_rx) = rtrb::RingBuffer::<FaceReport>::new(FACE_QUEUE);
        let (mut faults_tx, faults_rx) =
            rtrb::RingBuffer::<cpal::Error>::new(kabl_standalone::STREAM_ERROR_QUEUE);

        let (control_tx, control_rx) = rtrb::RingBuffer::<ToAudio>::new(control::QUEUE);
        // Sound previews: a clip the UI rendered, mixed on top of the rack below.
        let (preview_player, preview_voice) = kabl_ui::sound_preview::channel(collector.handle());
        let feedback = Arc::new(Feedback::default());
        let gate = Arc::new(AtomicU64::new(if restarting { 0 } else { u64::MAX }));
        // Measurement only (`KABL_LATENCY_FILE`): the callback reports each newly applied
        // revision with its time.
        let (applied_tx, applied_rx) = rtrb::RingBuffer::<(u64, f64)>::new(1024);
        let measure = std::env::var_os("KABL_LATENCY_FILE").is_some();
        // Test hooks: a small ring forces lost frames, a failure point forces a write error.
        let ring_frames = std::env::var("KABL_RECORD_RING_FRAMES")
            .ok()
            .and_then(|v| v.parse().ok());
        let (mut recorder, tap) = match ring_frames {
            Some(n) => record::pair_sized(sample_rate as u32, n),
            None => record::pair(sample_rate as u32),
        };
        recorder.fail_after = std::env::var("KABL_RECORD_FAIL_AFTER")
            .ok()
            .and_then(|v| v.parse().ok());

        let (steps_tx, steps_rx) = rtrb::RingBuffer::<SeqReport>::new(256);
        let (clocks_tx, clocks_rx) = rtrb::RingBuffer::<(ModuleId, bool, f64)>::new(64);
        let (delays_tx, delays_rx) = rtrb::RingBuffer::<(ModuleId, DelayLock, f32)>::new(64);
        let (lfos_tx, lfos_rx) = rtrb::RingBuffer::<(ModuleId, LfoSync)>::new(128);
        let (morphs_tx, morphs_rx) = rtrb::RingBuffer::<MorphReport>::new(128);

        let mut input = if request.input {
            kabl_standalone::input::AudioInput::open(sample_rate as u32)
        } else {
            kabl_standalone::input::AudioInput::closed(String::new())
        };
        let input_stream = input.stream.take();
        let input_lost = input.lost.clone();
        let input_status = input.status.clone();
        let input_rx = input.rx;
        let take_input = request.input;

        #[cfg(feature = "av")]
        let picture = {
            // The engine feeds the ring with any piece: once the stream plays, nothing but the
            // control queue reaches it, so a picture opened later could not be given a ring.
            let (picture, tx) = av::Picture::new();
            engine.telemetry(Some(tx));
            picture
        };

        let mut callback = OutputCallback {
            engine,
            control_rx,
            fb: feedback.clone(),
            preview_voice,
            measure,
            applied_tx,
            last_applied: 0,
            midi_consumer,
            last_start: None,
            t: timing.clone(),
            timeline: Box::new(Timeline::new()),
            left_ring: RingBuffer::new(RING_CAPACITY),
            right_ring: RingBuffer::new(RING_CAPACITY),
            take_input,
            input_rx,
            steps_tx,
            clocks_tx,
            delays_tx,
            lfos_tx,
            morphs_tx,
            keys,
            probe_tx,
            face_tx,
            audio_gate: gate.clone(),
            ready_for: 0,
            ready_frames: 0,
            tap,
            peaks,
            fault,
            fault_after,
            fault_sent: false,
            sample_rate,
            channels,
            rt_tried: !realtime,
            #[cfg(not(windows))]
            _rt_handle: None,
            #[cfg(test)]
            warmups: 0,
        };
        let on_error = move |err| {
            // On the audio thread: count, and hand the error over unformatted to the UI
            // thread, which logs and drops it (`hand_off_stream_error`).
            t_err.error(&err);
            kabl_standalone::hand_off_stream_error(err, &mut faults_tx, &t_err.errors);
        };
        // Room for the largest period the device reports; a longer one renders in pieces.
        let scratch_frames = match config.buffer_size() {
            cpal::SupportedBufferSize::Range { max, .. } => *max,
            cpal::SupportedBufferSize::Unknown => 8192,
        }
        .max(frames.unwrap_or(0))
        .max(1) as usize;
        let scratch = scratch_frames * channels;
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_output_stream(
                stream_config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| callback.process(data),
                on_error,
                None,
            ),
            cpal::SampleFormat::I16 => {
                build_converted::<i16>(&device, stream_config, callback, scratch, on_error)
            }
            cpal::SampleFormat::F64 => {
                build_converted::<f64>(&device, stream_config, callback, scratch, on_error)
            }
            // `playable` admits no other format, so this is I32.
            _ => build_converted::<i32>(&device, stream_config, callback, scratch, on_error),
        };

        log::info!(
            target: "audio",
            "device={:?} rate={sample_rate} channels={channels} buffer={:?}",
            device.description().map(|d| d.name().to_string()).ok(),
            stream_config.buffer_size
        );
        let (stream, status) = match stream {
            Ok(s) => match s.play() {
                Ok(()) => (
                    Some(s),
                    format!(
                        "playing {sample_rate} Hz, {channels} ch{}",
                        frames.map_or(String::new(), |n| format!(", {n} frames asked"))
                    ),
                ),
                Err(err) => (None, format!("failed to start audio stream: {err}")),
            },
            Err(err) => (None, format!("failed to build audio stream: {err}")),
        };
        let delivery = Delivery::new(
            stream.is_some().then_some(control_tx),
            collector.handle(),
            feedback,
            sample_rate,
            DEFAULT_VOICE_COUNT,
            Some(patch),
        );
        let host = AudioHost {
            gate,
            sample_rate,
            settings: format!(
                "{} · {sample_rate} Hz · {channels} channels · requested buffer {:?}{}",
                device
                    .description()
                    .map_or("unknown output".into(), |d| d.name().to_string()),
                stream_config.buffer_size,
                if take_input {
                    format!(" · {input_status}")
                } else {
                    String::new()
                }
            ),
            collector,
            status,
            steps_rx: Some(steps_rx),
            clocks_rx: Some(clocks_rx),
            delays_rx: Some(delays_rx),
            lfos_rx: Some(lfos_rx),
            morphs_rx: Some(morphs_rx),
            recorder: stream.is_some().then_some(recorder),
            timing: stream.is_some().then_some(timing),
            probe_rx: stream.is_some().then_some(probe_rx),
            face_rx: stream.is_some().then_some(face_rx),
            faults_rx: stream.is_some().then_some(faults_rx),
            applied_rx: (stream.is_some() && measure).then_some(applied_rx),
            preview: stream.is_some().then_some(preview_player),
            asio_open_failed: asio_tried.filter(|_| stream.is_none()),
            _stream: stream,
            #[cfg(feature = "av")]
            picture: Some(picture),
            _input: input_stream,
            input_lost: take_input.then_some(input_lost),
            asio,
        };
        (host, delivery)
    }
}

/// An output stream in a sample format other than f32: the callback renders into a scratch
/// buffer allocated here, off the audio thread, and each sample is converted.
fn build_converted<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut callback: OutputCallback,
    scratch: usize,
    on_error: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, cpal::Error>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let mut buf = vec![0.0f32; scratch];
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            render_converted(data, &mut buf, |b| callback.process(b));
        },
        on_error,
        None,
    )
}

/// Renders `out` through `buf` in pieces of at most `buf.len()` samples, converting each.
fn render_converted<T: cpal::Sample + cpal::FromSample<f32>>(
    out: &mut [T],
    buf: &mut [f32],
    mut render: impl FnMut(&mut [f32]),
) {
    for piece in out.chunks_mut(buf.len()) {
        let b = &mut buf[..piece.len()];
        render(b);
        for (o, s) in piece.iter_mut().zip(b.iter()) {
            *o = T::from_sample(*s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpal::Sample;

    #[test]
    fn asio_outputs_follow_the_system_outputs_by_name() {
        let listed = asio_listed(vec![
            (0, "Focusrite USB ASIO".into()),
            (2, "ASIO4ALL v2".into()),
        ]);
        assert_eq!(
            listed,
            vec![
                (0, "ASIO: Focusrite USB ASIO".to_string()),
                (2, "ASIO: ASIO4ALL v2".to_string())
            ]
        );
        assert_eq!(asio_name(&listed[1].1), Some("ASIO4ALL v2"));
        assert_eq!(asio_name("Speakers (Realtek(R) Audio)"), None);
        // A remembered ASIO output is found like any other; a missing one keeps the default.
        let mut outputs = vec![(0, "Speakers".to_string())];
        outputs.extend(listed);
        let (open, missing) =
            remembered_output(&Choice::Named("ASIO: ASIO4ALL v2".into()), &outputs);
        assert_eq!(open, Some((2, "ASIO: ASIO4ALL v2".to_string())));
        assert_eq!(missing, None);
        let (open, missing) = remembered_output(&Choice::Named("ASIO: Gone".into()), &outputs[..1]);
        assert_eq!((open, missing), (None, Some("ASIO: Gone".to_string())));
    }

    #[test]
    fn a_system_output_named_like_an_asio_entry_opens_on_the_system_host() {
        assert_eq!(
            asio_driver("ASIO: Focusrite USB ASIO", false),
            Some("Focusrite USB ASIO")
        );
        assert_eq!(asio_driver("ASIO: Focusrite USB ASIO", true), None);
        assert_eq!(asio_driver("Speakers", false), None);
    }

    fn opened_for(device: (usize, String)) -> AudioHost {
        let request = AudioRequest {
            rate: None,
            frames: None,
            realtime: false,
            device: Some(device),
            input: false,
        };
        let (_, notes) = rtrb::RingBuffer::new(16);
        let peaks = Arc::new(record::PeakTap::default());
        let patch = kabl_standalone::default_patch();
        let keys = Arc::new(AtomicU64::new(0));
        AudioHost::start(&patch, notes, keys, &request, false, peaks).0
    }

    // No ASIO driver opens here (none on Linux or on the Windows CI runner), so an ASIO pick
    // takes the real "did not open" path.
    #[test]
    fn an_asio_output_that_does_not_open_goes_back_to_the_previous_output_once() {
        let asio = (0, "ASIO: Gone Driver".to_string());
        let audio = opened_for(asio.clone());
        assert!(audio._stream.is_none());
        assert_eq!(audio.asio_open_failed, Some(asio.clone()));
        let speakers = Some((1, "Speakers".to_string()));
        let mut previous = Some(speakers.clone());
        let (back, why) = asio_fallback(&audio, &Some(asio.clone()), &mut previous).unwrap();
        assert_eq!(back, speakers);
        assert!(why.starts_with("ASIO: Gone Driver did not open (output \"ASIO: Gone Driver\""));
        // Taken once: a fallback that fails too does not loop.
        assert_eq!(asio_fallback(&audio, &Some(asio), &mut previous), None);
    }

    #[test]
    fn a_failure_from_an_earlier_output_does_not_revert_a_new_asio_pick() {
        let mut previous = Some(None);
        // The remembered system output is gone; then the user picks an ASIO output.
        let audio = opened_for((usize::MAX, "Unplugged".to_string()));
        assert_eq!(audio.asio_open_failed, None);
        let pick = Some((0, "ASIO: New".to_string()));
        assert_eq!(asio_fallback(&audio, &pick, &mut previous), None);
        // One ASIO output failed; the user picks another before the next Retry.
        let audio = opened_for((0, "ASIO: Old".to_string()));
        assert!(audio.asio_open_failed.is_some());
        assert_eq!(asio_fallback(&audio, &pick, &mut previous), None);
        assert_eq!(previous, Some(None));
    }

    #[test]
    fn a_refused_rate_or_patch_does_not_fall_back() {
        // Those paths keep `asio_open_failed` empty: the output itself opened.
        let audio =
            AudioHost::offline(Collector::new(), "no usable f32 audio output config".into());
        let mut previous = Some(None);
        let pick = Some((0, "ASIO: Driver".to_string()));
        assert_eq!(asio_fallback(&audio, &pick, &mut previous), None);
        assert_eq!(previous, Some(None));
    }

    #[test]
    fn converted_output_renders_every_sample_in_pieces() {
        let mut out = [0i32; 10];
        let mut buf = [0.0f32; 4];
        let mut calls = 0;
        render_converted(&mut out, &mut buf, |b| {
            calls += 1;
            b.fill(0.5);
        });
        assert_eq!(calls, 3);
        assert!(out.iter().all(|&s| s == i32::from_sample(0.5f32)));
        assert!(out[0] > i32::MAX / 4);
    }
}
