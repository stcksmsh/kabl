use super::*;
use basedrop::Collector;
use kabl_engine::keyboard::{KeyEvent, MidiEvent, Source};
use kabl_engine::runtime::Feedback;
use kabl_standalone::default_patch;
use kabl_ui::control::{self, Delivery};
use kabl_ui::{record, PatchEditor, UiState};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// A tap (a pad or a learned note) wakes the UI like a CC does, so a learn the pump finishes
/// ends on the next frame instead of swallowing the notes that follow it.
#[test]
fn a_tap_requests_a_repaint() {
    let (notes, _notes_rx) = rtrb::RingBuffer::<Note>::new(64);
    let (mut midi, _cc, _taps) = Midi::new(notes);
    midi.port = Some("KL Essential 49 mk3 MIDI 24:0".into());
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/cue-macros");
    let editor = PatchEditor::from_log(kabl_core::load(&dir).unwrap());
    midi.sync_pads(editor.state(), &UiState::default());
    let ctx = egui::Context::default();
    let n = Arc::new(AtomicU64::new(0));
    let n2 = n.clone();
    ctx.set_request_repaint_callback(move |_| {
        n2.fetch_add(1, Ordering::Relaxed);
    });
    let mut sink = midi.sink.lock().unwrap();
    sink.ctx = Some(ctx);
    on_message(&mut sink, &[0x99, 40, 100]);
    assert_eq!(n.load(Ordering::Relaxed), 1, "a pad tap asks for a frame");
}

/// D06: CC 1 is the wheel for the audio thread and still a learnable CC for mappings
/// (soft takeover unchanged); bend and CC 121 go only to the audio thread; other CCs
/// only to the control thread; a disconnect ends the controller source, not everything.
#[test]
fn midi_messages_reach_the_wheel_and_the_mappings() {
    let (notes, mut notes_rx) = rtrb::RingBuffer::<Note>::new(64);
    let (mut midi, mut cc_rx, _taps) = Midi::new(notes);
    let send = |d: &[u8]| on_message(&mut midi.sink.lock().unwrap(), d);
    send(&[0xB2, 1, 99]);
    send(&[0xE2, 0, 0x60]);
    send(&[0xB2, 121, 0]);
    send(&[0xB2, 74, 10]);
    send(&[0x92, 60, 0]);
    let got: Vec<MidiEvent> = std::iter::from_fn(|| notes_rx.pop().ok().map(|n| n.1)).collect();
    let ev = |e| MidiEvent::new(Source::Controller, 2, e);
    assert_eq!(
        got,
        [
            ev(KeyEvent::Wheel(99)),
            ev(KeyEvent::Bend(0x60 << 7)),
            ev(KeyEvent::ResetControllers),
            ev(KeyEvent::Off { note: 60 }),
        ]
    );
    let ccs: Vec<(u8, u8, u8)> = std::iter::from_fn(|| cc_rx.pop().ok().map(|c| c.0)).collect();
    assert_eq!(ccs, [(2, 1, 99), (2, 74, 10)]);
    midi.disconnect();
    assert!(
        notes_rx.pop().is_err(),
        "nothing was connected: nothing to end"
    );
    midi.port = Some("kabl-player".into());
    midi.disconnect();
    assert_eq!(
        notes_rx.pop().unwrap().1,
        MidiEvent::new(Source::Controller, 0, KeyEvent::SourceLost)
    );
}

#[test]
fn delayed_compile_failure_and_repair_update_the_visible_notice() {
    let patch = default_patch();
    let collector = basedrop::Collector::new();
    let (tx, _rx) = rtrb::RingBuffer::new(control::QUEUE);
    let mut delivery = Delivery::new(
        Some(tx),
        collector.handle(),
        Arc::new(Feedback::default()),
        48000.0,
        8,
        Some(&patch),
    );
    delivery.async_compile = true;
    delivery.compile_delay_ms = 80;
    let mut editor = PatchEditor::seed_from(&patch);
    let mut notice = CompileNotice::new(&delivery);
    let mut status = "audio running · current graph installed".to_string();
    editor.add_module("no-such-module", kabl_core::Vec2 { x: 0.0, y: 0.0 });
    assert_eq!(
        delivery.sync(editor.state(), false, false),
        control::Outcome::Compiled
    );
    assert!(notice.observe(AudioPhase::Running, &mut status, &delivery));
    assert!(status.contains("compiling"));
    assert!(notice.error.is_none(), "the worker has not finished yet");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while delivery.compile_error.is_none() {
        delivery.flush();
        assert!(
            std::time::Instant::now() < deadline,
            "compile failure timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(notice.observe(AudioPhase::Running, &mut status, &delivery));
    assert!(status.contains("recompile failed"));
    assert!(notice.error.as_deref().unwrap().contains("no-such-module"));
    assert!(!notice.observe(AudioPhase::Running, &mut status, &delivery));

    editor.undo();
    assert_eq!(
        delivery.sync(editor.state(), false, false),
        control::Outcome::Compiled
    );
    assert!(
        delivery.compile_error.is_some(),
        "failure remains visible while compiling"
    );
    assert!(notice.observe(AudioPhase::Running, &mut status, &delivery));
    assert!(status.contains("recompile failed"));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while delivery.compile_error.is_some() {
        delivery.flush();
        assert!(
            std::time::Instant::now() < deadline,
            "compile repair timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(notice.observe(AudioPhase::Running, &mut status, &delivery));
    assert!(notice.error.is_none());
    assert!(
        status.contains("queued"),
        "must not claim playback before callback ack"
    );
    assert!(!notice.observe(AudioPhase::Running, &mut status, &delivery));
    assert!(status.contains("queued"));
    delivery
        .feedback
        .applied_rev
        .store(delivery.rev(), Ordering::Relaxed);
    assert!(!notice.observe(AudioPhase::Running, &mut status, &delivery));
    assert!(status.contains("installed"));

    // A failed retry leaves an actionable status even when a later edit compiles.
    editor.add_module("no-such-module", kabl_core::Vec2 { x: 0.0, y: 0.0 });
    assert_eq!(
        delivery.sync(editor.state(), false, false),
        control::Outcome::Compiled
    );
    status = "document cannot play: invalid graph; edit to repair, then Retry".into();
    assert!(notice.observe(AudioPhase::Failed, &mut status, &delivery));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while delivery.compile_error.is_none() {
        delivery.flush();
        assert!(
            std::time::Instant::now() < deadline,
            "retry compile failure timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(notice.observe(AudioPhase::Failed, &mut status, &delivery));
    editor.undo();
    assert_eq!(
        delivery.sync(editor.state(), false, false),
        control::Outcome::Compiled
    );
    notice.observe(AudioPhase::Failed, &mut status, &delivery);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while delivery.compile_error.is_some() {
        delivery.flush();
        assert!(
            std::time::Instant::now() < deadline,
            "retry repair timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(notice.observe(AudioPhase::Failed, &mut status, &delivery));
    assert!(status.contains("Retry"));
    assert!(!status.contains("playing"));
}

/// The real control pump and cpal callback keep processing a mapped CC while a 500 ms
/// Save or Open worker runs. The environment has a software PCM, not a controller.
#[test]
#[ignore = "set ALSA_CONFIG_PATH to an ALSA null PCM and run explicitly"]
fn cc_to_callback_during_delayed_save_and_open() {
    use kabl_ui::{
        browser,
        library::{Library, Meta},
        routing,
    };
    let dir = tempfile::tempdir().unwrap();
    let factory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches");
    let log = kabl_core::load(&factory.join("composition")).unwrap();
    // The library reads packed `.kabl` factory files, not the raw `patches/` folders.
    let mut lib = Library::open(
        Some(kabl_ui::library::built_factory_dir()),
        dir.path().to_path_buf(),
    );
    let meta = Meta {
        name: "CC latency piece".into(),
        ..Meta::default()
    };
    let id = lib.save(&log, meta, None).unwrap();
    let editor = PatchEditor::from_log(log);
    let mut ui = UiState::default();
    ui.library = Some(lib);
    ui.doc = Some(browser::Doc::new(
        "CC latency piece",
        browser::DocOrigin::Library(id),
        editor.state(),
    ));
    ui.browser.async_io = true;
    ui.browser.io_delay_ms = 500;
    let (_, notes_rx) = rtrb::RingBuffer::new(1024);
    let request = AudioRequest {
        rate: Some(48000),
        frames: Some(256),
        realtime: false,
        device: None,
        input: false,
    };
    let (mut host, mut delivery) = AudioHost::start(
        editor.state(),
        notes_rx,
        Arc::new(AtomicU64::new(0)),
        &request,
        false,
        Arc::new(record::PeakTap::default()),
    );
    assert!(host._stream.is_some(), "{}", host.status);
    delivery.async_compile = true;
    let feedback = delivery.feedback.clone();
    let core = Arc::new(Mutex::new(Core {
        editor,
        ui,
        delivery,
        latency: None,
        progress: None,
        record_finish: None,
        record_dir: String::new(),
        record_last: None,
        cc_cutoff: f64::NEG_INFINITY,
        stale_cc: 0,
    }));
    let (mut cc_tx, cc_rx) = rtrb::RingBuffer::new(128);
    let stop = Arc::new(AtomicBool::new(false));
    let pump_core = core.clone();
    let pump_stop = stop.clone();
    let (_, taps_rx) = rtrb::RingBuffer::new(1);
    let pump_thread = std::thread::spawn(move || {
        pump(
            pump_core,
            cc_rx,
            taps_rx,
            pump_stop,
            egui::Context::default(),
            None,
        )
    });

    let send_and_measure =
        |core: &Arc<Mutex<Core>>, tx: &mut rtrb::Producer<((u8, u8, u8), f64)>| {
            let c = core.lock().unwrap();
            let before = c.delivery.rev();
            let state = c.editor.state();
            let module = &state.modules[&3];
            let info = kabl_modules::registry::info_for(&module.kind).unwrap();
            let p = info.params.iter().find(|p| p.name == "m1").unwrap();
            let at = (routing::base_value(state, 3, p) * 127.0).round() as u8;
            drop(c);
            let moved = if at < 107 { at + 20 } else { at - 20 };
            let start = std::time::Instant::now();
            tx.push(((0, 20, at), clock_s())).unwrap();
            tx.push(((0, 20, moved), clock_s())).unwrap();
            let deadline = start + std::time::Duration::from_millis(350);
            loop {
                let rev = core.lock().unwrap().delivery.rev();
                if rev > before && Feedback::get(&feedback.applied_rev) >= rev {
                    return start.elapsed();
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "CC did not reach callback within 350 ms during file I/O"
                );
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
    {
        let mut c = core.lock().unwrap();
        let Core { editor, ui, .. } = &mut *c;
        assert!(browser::save(editor, ui, None).is_none());
        assert!(browser::io_busy(ui));
    }
    let save_latency = send_and_measure(&core, &mut cc_tx);
    assert!(core.lock().unwrap().ui.browser.async_io);
    let save_deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        let mut c = core.lock().unwrap();
        if !browser::io_busy(&c.ui) {
            break;
        }
        assert!(
            std::time::Instant::now() < save_deadline,
            "Save worker did not finish"
        );
        let Core { editor, ui, .. } = &mut *c;
        browser::poll_io(editor, ui);
        drop(c);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    {
        let mut c = core.lock().unwrap();
        let Core { editor, ui, .. } = &mut *c;
        browser::perform(
            editor,
            ui,
            browser::Pending::Open("factory:palette/pad".into()),
        );
        assert!(browser::io_busy(ui));
        ui.takeover.clear();
    }
    let open_latency = send_and_measure(&core, &mut cc_tx);
    eprintln!(
        "CC to callback during 500 ms worker: Save {:.1} ms, Open {:.1} ms",
        save_latency.as_secs_f64() * 1e3,
        open_latency.as_secs_f64() * 1e3
    );
    assert!(save_latency.as_millis() < 350 && open_latency.as_millis() < 350);
    let open_deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        let mut c = core.lock().unwrap();
        if !browser::io_busy(&c.ui) {
            assert!(matches!(
                c.ui.browser.dialog,
                Some(browser::Dialog::Unsaved { .. })
            ));
            break;
        }
        assert!(
            std::time::Instant::now() < open_deadline,
            "Open worker did not finish"
        );
        let Core { editor, ui, .. } = &mut *c;
        browser::poll_io(editor, ui);
        drop(c);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    stop.store(true, Ordering::Release);
    pump_thread.thread().unpark();
    pump_thread.join().unwrap();
    drop(host._stream.take());
    drop(core);
    host.collector.collect();
}

#[test]
fn callback_failure_sticks_and_xrun_alone_does_not_fail() {
    let timing = Arc::new(CallbackTiming::default());
    let gate = Arc::new(AtomicU64::new(u64::MAX));
    let mut p = Progress::new(timing.clone(), gate.clone());
    timing.xruns.store(3, Ordering::Relaxed);
    timing.count.store(8, Ordering::Relaxed);
    p.observe();
    assert_eq!(p.failure, None);
    p.at = std::time::Instant::now() - std::time::Duration::from_secs(2);
    p.observe();
    assert_eq!(p.failure, Some(AudioPhase::Stalled));
    assert_eq!(gate.load(Ordering::Relaxed), 0);
    timing.count.store(9, Ordering::Relaxed);
    p.observe();
    assert_eq!(p.failure, Some(AudioPhase::Stalled));
    gate.store(2, Ordering::Relaxed);
    p.observe();
    assert_eq!(
        gate.load(Ordering::Relaxed),
        0,
        "sticky failure closes a later gate too"
    );
}

#[test]
fn stale_callback_cannot_reopen_a_failed_or_revised_gate() {
    let gate = AtomicU64::new(4);
    // Callback read revision 4; the detector failed or an edit became revision 5.
    gate.store(0, Ordering::Release);
    assert!(!unmute_if_current(&gate, 4));
    assert_eq!(gate.load(Ordering::Acquire), 0);
    gate.store(5, Ordering::Release);
    assert!(!unmute_if_current(&gate, 4));
    assert_eq!(gate.load(Ordering::Acquire), 5);
    assert!(unmute_if_current(&gate, 5));
    assert_eq!(gate.load(Ordering::Acquire), u64::MAX);
}

#[test]
fn retry_boundary_discards_only_earlier_cc_arrivals() {
    let events = [((0, 24, 50), 1.0), ((0, 46, 127), 2.0), ((0, 24, 60), 3.0)];
    let mut fresh = Vec::new();
    let (dropped, earliest) = fresh_cc(&events, 2.0, &mut fresh);
    assert_eq!(dropped, 2);
    assert_eq!(earliest, 3.0);
    assert_eq!(fresh, vec![(0, 24, 60)]);
}

/// Opt-in cpal stream and callback test against an ALSA null PCM. No physical device.
#[test]
#[ignore = "set ALSA_CONFIG_PATH to an ALSA null PCM and run explicitly"]
fn actual_backend_repeated_reopen_and_fault() {
    let patch = default_patch();
    let request = AudioRequest {
        rate: Some(48000),
        frames: Some(256),
        realtime: false,
        device: None,
        input: false,
    };
    let keys = Arc::new(AtomicU64::new(0));
    let peaks = Arc::new(record::PeakTap::default());
    let (_, rx) = rtrb::RingBuffer::new(1024);
    let mut invalid = request.clone();
    invalid.device = Some((usize::MAX, "missing".into()));
    let (unavailable, _) =
        AudioHost::start(&patch, rx, keys.clone(), &invalid, true, peaks.clone());
    assert!(unavailable._stream.is_none());
    let mut old = AudioHost::offline(Collector::new(), "offline".into());
    for (fail, delay) in [(true, 20), (false, 0), (false, 0)] {
        let (notes, rx) = rtrb::RingBuffer::new(1024);
        let at = std::time::Instant::now();
        let old_delivery = old.offline_delivery(&patch);
        let mut done = retry_worker(
            (old, old_delivery),
            notes,
            rx,
            keys.clone(),
            request.clone(),
            peaks.clone(),
            RetryFault {
                delay_ms: delay,
                fail_reopen: fail,
            },
        );
        assert_eq!(done.retired_graphs, 0);
        assert!(at.elapsed().as_millis() >= delay as u128);
        assert_eq!(done.audio._stream.is_some(), !fail);
        if !fail {
            assert_eq!(
                done.delivery.sync(&patch, true, true),
                control::Outcome::Compiled
            );
            done.audio
                .gate
                .store(done.delivery.rev(), Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(120));
            assert!(
                done.audio
                    .timing
                    .as_ref()
                    .unwrap()
                    .count
                    .load(Ordering::Relaxed)
                    > 0
            );
            assert_eq!(done.audio.gate.load(Ordering::Relaxed), u64::MAX);
        }
        drop(done.delivery);
        drop(done.notes);
        old = done.audio;
    }
    drop(old._stream.take());
    old.collector.collect();
    assert_eq!(old.collector.alloc_count(), 0);
}

/// Exercises the production cpal closure, including queue drain, MIDI, reports, gate,
/// recording tap and timing, after two startup callbacks. Requires ALSA null PCM.
#[test]
#[ignore = "set ALSA_CONFIG_PATH to an ALSA null PCM and run explicitly"]
fn production_callback_warmed_path_has_no_alloc_or_dealloc() {
    let patch = default_patch();
    let (mut notes, rx) = rtrb::RingBuffer::new(1024);
    let request = AudioRequest {
        rate: Some(48000),
        frames: Some(256),
        realtime: false,
        device: None,
        input: false,
    };
    let (mut host, mut delivery) = AudioHost::start(
        &patch,
        rx,
        Arc::new(AtomicU64::new(0)),
        &request,
        true,
        Arc::new(record::PeakTap::default()),
    );
    assert!(host._stream.is_some(), "{}", host.status);
    assert_eq!(
        delivery.sync(&patch, true, true),
        control::Outcome::Compiled
    );
    host.gate.store(delivery.rev(), Ordering::Relaxed);
    let dir = tempfile::tempdir().unwrap();
    host.recorder
        .as_mut()
        .unwrap()
        .start_at(dir.path().join("callback.wav"))
        .unwrap();
    notes
        .push(note_now(KeyEvent::On {
            note: 60,
            velocity: 96,
        }))
        .unwrap();
    // D06: expression through the timeline's queue in the same warmed callbacks.
    for e in [
        KeyEvent::Bend(12000),
        KeyEvent::Wheel(90),
        KeyEvent::Sustain(true),
    ] {
        notes.push(note_now(e)).unwrap();
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(host.gate.load(Ordering::Relaxed), u64::MAX);
    drop(host._stream.take());
    assert!(host.timing.as_ref().unwrap().count.load(Ordering::Relaxed) > 2);
    assert_eq!(super::alloc_count::ALLOCS.load(Ordering::Relaxed), 0);
    assert_eq!(super::alloc_count::DEALLOCS.load(Ordering::Relaxed), 0);
    assert!(host.recorder.as_mut().unwrap().stop().is_some());
    drop(delivery);
    host.collector.collect();
}

#[test]
#[ignore = "set ALSA_CONFIG_PATH to an ALSA null PCM and run explicitly"]
fn actual_callback_fault_sticks_and_mutes() {
    std::env::set_var("KABL_AUDIO_FAULT", "stall");
    std::env::set_var("KABL_AUDIO_FAULT_AFTER", "3");
    let patch = default_patch();
    let (_, rx) = rtrb::RingBuffer::new(1024);
    let request = AudioRequest {
        rate: Some(48000),
        frames: Some(256),
        realtime: false,
        device: None,
        input: false,
    };
    let (mut host, delivery) = AudioHost::start(
        &patch,
        rx,
        Arc::new(AtomicU64::new(0)),
        &request,
        false,
        Arc::new(record::PeakTap::default()),
    );
    assert!(host._stream.is_some(), "{}", host.status);
    let mut progress = Progress::new(host.timing.as_ref().unwrap().clone(), host.gate.clone());
    std::thread::sleep(std::time::Duration::from_millis(120));
    progress.observe();
    assert!(progress.last >= 3);
    std::thread::sleep(std::time::Duration::from_millis(1600));
    progress.observe();
    assert_eq!(progress.failure, Some(AudioPhase::Stalled));
    assert_eq!(host.gate.load(Ordering::Relaxed), 0);
    drop(delivery);
    drop(host._stream.take());
    host.collector.collect();
    assert_eq!(host.collector.alloc_count(), 0);
    std::env::remove_var("KABL_AUDIO_FAULT");
    std::env::remove_var("KABL_AUDIO_FAULT_AFTER");
}

/// One frame of the real UI with these key events.
fn key_frame(
    ctx: &egui::Context,
    editor: &mut PatchEditor,
    ui: &mut UiState,
    events: Vec<egui::Event>,
) {
    let size = egui::vec2(1280.0, 800.0);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    ctx.begin_pass(egui::RawInput {
        screen_rect: Some(screen),
        events,
        focused: true,
        ..Default::default()
    });
    let mut root = egui::Ui::new(
        ctx.clone(),
        egui::Id::new("root"),
        egui::UiBuilder::new().max_rect(screen),
    );
    kabl_ui::show(editor, ui, &mut root);
    drop(ctx.end_pass());
}

fn key_events(keys: &[egui::Key], pressed: bool) -> Vec<egui::Event> {
    keys.iter()
        .map(|&key| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        })
        .collect()
}

/// L2: with no MIDI device, computer keys A..K play a keyboard preset through the standalone's
/// note queue: the status bar counts voices, the audio is not silent, and letting go sends
/// one note-off per key.
#[test]
fn computer_keys_play_a_keyboard_preset_without_midi() {
    use egui::Key;
    use kabl_engine::patch_engine::PatchEngine;
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/velvet-tine");
    let log = kabl_core::load(&dir).unwrap();
    let collector = basedrop::Collector::new();
    let mut engine = PatchEngine::new(
        &collector.handle(),
        log.state(),
        48000.0,
        kabl_standalone::DEFAULT_VOICE_COUNT,
    )
    .unwrap();
    let mut editor = PatchEditor::from_log(log);
    let mut ui = UiState::default();
    ui.keys.computer = true;
    let (notes, mut notes_rx) = rtrb::RingBuffer::<Note>::new(1024);
    let (midi, _cc, _taps) = Midi::new(notes);
    assert!(midi.port.is_none(), "no MIDI device");
    let ctx = egui::Context::default();
    key_frame(&ctx, &mut editor, &mut ui, Vec::new());
    let row = [
        Key::A,
        Key::S,
        Key::D,
        Key::F,
        Key::G,
        Key::H,
        Key::J,
        Key::K,
    ];
    let mut play = |ui: &mut UiState, engine: &mut PatchEngine, blocks: usize| {
        midi.send_keys(ui);
        let mut got = Vec::new();
        while let Ok((_, e)) = notes_rx.pop() {
            got.push(e.event);
            engine.key_at(e, 0);
        }
        let mut peak = 0.0f32;
        let (mut l, mut r) = (
            [0.0; kabl_engine::graph::BLOCK],
            [0.0; kabl_engine::graph::BLOCK],
        );
        for _ in 0..blocks {
            engine.process_block(&mut l, &mut r);
            peak = l.iter().fold(peak, |m, x| m.max(x.abs()));
        }
        let (held, sounding) = engine.keys();
        midi.keys
            .store(pack_keys(held, sounding), Ordering::Relaxed);
        (got, peak)
    };
    key_frame(&ctx, &mut editor, &mut ui, key_events(&row, true));
    let (on, peak) = play(&mut ui, &mut engine, 200);
    let notes: Vec<KeyEvent> = [60, 62, 64, 65, 67, 69, 71, 72]
        .map(|note| KeyEvent::On {
            note,
            velocity: 100,
        })
        .into();
    assert_eq!(on, notes);
    assert!(peak > 1e-3, "silent: {peak}");
    key_frame(&ctx, &mut editor, &mut ui, Vec::new());
    assert!(midi.voices().0 > 0, "status bar shows voices");
    assert_eq!(engine.keys().0, 8);
    key_frame(&ctx, &mut editor, &mut ui, key_events(&row, false));
    let (off, _) = play(&mut ui, &mut engine, 1);
    let offs: Vec<KeyEvent> = [60, 62, 64, 65, 67, 69, 71, 72]
        .map(|note| KeyEvent::Off { note })
        .into();
    let mut off = off;
    off.sort_by_key(|e| match e {
        KeyEvent::Off { note } => *note,
        _ => 0,
    });
    assert_eq!(off, offs);
    assert_eq!(engine.keys().0, 0, "every key released");
}

/// A controller C4 and a computer-key C4 are two keys: the controller's note-off, Notes Off
/// and unplug end only the controller's, and the computer key's own release ends its note.
#[test]
fn computer_keys_and_a_controller_never_end_each_others_notes() {
    use kabl_engine::patch_engine::PatchEngine;
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/velvet-tine");
    let log = kabl_core::load(&dir).unwrap();
    let collector = basedrop::Collector::new();
    let mut engine = PatchEngine::new(
        &collector.handle(),
        log.state(),
        48000.0,
        kabl_standalone::DEFAULT_VOICE_COUNT,
    )
    .unwrap();
    let mut ui = UiState::default();
    let (notes, mut notes_rx) = rtrb::RingBuffer::<Note>::new(1024);
    let (midi, _cc, _taps) = Midi::new(notes);
    let c4 = KeyEvent::On {
        note: 60,
        velocity: 100,
    };
    let mut keys = |engine: &mut PatchEngine, ui: &mut UiState| {
        midi.send_keys(ui);
        while let Ok((_, e)) = notes_rx.pop() {
            engine.key_at(e, 0);
        }
        engine.keys().0
    };
    let controller =
        |engine: &mut PatchEngine, e| engine.key_at(MidiEvent::new(Source::Controller, 0, e), 0);
    controller(&mut engine, c4);
    ui.keys.out.push(c4);
    assert_eq!(keys(&mut engine, &mut ui), 2, "two C4 keys held");
    controller(&mut engine, KeyEvent::Off { note: 60 });
    assert_eq!(
        keys(&mut engine, &mut ui),
        1,
        "the computer key's C4 plays on"
    );
    for e in [c4, KeyEvent::NotesOff] {
        controller(&mut engine, e);
    }
    assert_eq!(
        keys(&mut engine, &mut ui),
        1,
        "Notes Off ends only the controller's"
    );
    controller(&mut engine, c4);
    controller(&mut engine, KeyEvent::SourceLost);
    assert_eq!(
        keys(&mut engine, &mut ui),
        1,
        "unplugging ends only the controller's"
    );
    ui.keys.out.push(KeyEvent::Off { note: 60 });
    assert_eq!(keys(&mut engine, &mut ui), 0);
}

/// kabl.desktop's `StartupWMClass=kabl` and the launcher icon both hang on the window's app
/// id and icon. The icon must fit a 65536-long `_NET_WM_ICON` read (width, height, pixels).
#[test]
fn window_has_the_kabl_app_id_and_an_icon_window_managers_can_read() {
    let viewport = window_options([1280.0, 800.0]).viewport;
    assert_eq!(viewport.app_id.as_deref(), Some("kabl"));
    let icon = viewport.icon.expect("window icon");
    assert!(icon.width > 0 && icon.height > 0);
    assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    assert!(
        2 + icon.width * icon.height <= 65536,
        "{}x{}",
        icon.width,
        icon.height
    );
}

/// KeyLab Essential mk3 pads through the real input path (`on_message`, the tap queue, the
/// control thread, delivery to the audio queue) on `patches/cue-macros`: pad N launches cue N
/// as a click does and does not play; the same pad again within the double-tap window jumps,
/// after it launches again; two pads are two launches; a pad with no cue does nothing; other
/// notes, and every note with no KeyLab, play as before.
#[test]
fn keylab_pads_launch_cues_and_other_notes_still_play() {
    use kabl_core::{ModuleId, PatchState};
    use kabl_engine::patch_engine::Command;
    use kabl_engine::runtime::ToAudio;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/cue-macros");
    let editor = PatchEditor::from_log(kabl_core::load(&dir).unwrap());
    let state = editor.state().clone();
    let module = *state
        .modules
        .iter()
        .find(|(_, m)| m.kind == "cues")
        .unwrap()
        .0;
    let collector = Collector::new();
    let (tx, mut audio_rx) = rtrb::RingBuffer::new(control::QUEUE);
    let delivery = Delivery::new(
        Some(tx),
        collector.handle(),
        Arc::new(Feedback::default()),
        48000.0,
        8,
        Some(&state),
    );
    let core = Arc::new(Mutex::new(Core {
        editor,
        ui: UiState::default(),
        delivery,
        latency: None,
        progress: None,
        record_finish: None,
        record_dir: String::new(),
        record_last: None,
        cc_cutoff: f64::NEG_INFINITY,
        stale_cc: 0,
    }));
    let (notes, mut notes_rx) = rtrb::RingBuffer::<Note>::new(64);
    let (mut midi, cc_rx, taps_rx) = Midi::new(notes);
    midi.port = Some("KL Essential 49 mk3 MIDI 24:0".into());
    midi.sync_pads(&state, &UiState::default());
    let stop = Arc::new(AtomicBool::new(false));
    let (pump_core, pump_stop) = (core.clone(), stop.clone());
    let pump_thread = std::thread::spawn(move || {
        pump(
            pump_core,
            cc_rx,
            taps_rx,
            pump_stop,
            egui::Context::default(),
            None,
        )
    });

    type Launch = fn(&mut Vec<Command>, &PatchState, ModuleId, usize) -> Result<(), String>;
    let want = |f: Launch, n| {
        let mut out = Vec::new();
        f(&mut out, &state, module, n).unwrap();
        out
    };
    let mut sent = |count: usize| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut out = Vec::new();
        while out.len() < count && std::time::Instant::now() < deadline {
            match audio_rx.pop() {
                Ok(ToAudio::Command(c)) => out.push(c),
                Ok(_) => {}
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(2)),
            }
        }
        out
    };
    let pad = |midi: &Midi, n: usize| {
        let note = [40, 41, 42, 43, 36, 37, 38, 39][n - 1];
        on_message(&mut midi.sink.lock().unwrap(), &[0x99, note, 100]);
    };
    let jump = want(kabl_ui::cues::jump, 1);
    assert!(!jump.is_empty(), "cue 1 has macros to jump");
    assert_ne!(want(kabl_ui::cues::launch, 1), jump);

    pad(&midi, 1);
    assert_eq!(
        sent(1),
        want(kabl_ui::cues::launch, 1),
        "a tap launches as a click does"
    );
    std::thread::sleep(std::time::Duration::from_millis(400));
    pad(&midi, 1);
    assert_eq!(
        sent(1),
        want(kabl_ui::cues::launch, 1),
        "after the window: a launch again"
    );
    pad(&midi, 1);
    assert_eq!(sent(1), jump, "the same pad within the window jumps");
    std::thread::sleep(std::time::Duration::from_millis(400));
    pad(&midi, 2);
    pad(&midi, 3);
    assert_eq!(
        sent(2),
        [
            want(kabl_ui::cues::launch, 2),
            want(kabl_ui::cues::launch, 3)
        ]
        .concat(),
        "two pads: two launches"
    );
    // The patch has four cues: pad 7 does nothing, and says nothing.
    pad(&midi, 7);
    pad(&midi, 4);
    assert_eq!(sent(1), want(kabl_ui::cues::launch, 4));
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(audio_rx.pop().is_err(), "pad 7 sent nothing");
    {
        let c = core.lock().unwrap();
        assert_eq!(c.ui.last_cue.get(&module), Some(&4));
        assert_eq!(c.ui.last_message, None);
    }
    stop.store(true, Ordering::Release);
    pump_thread.thread().unpark();
    pump_thread.join().unwrap();

    let played = |notes_rx: &mut rtrb::Consumer<Note>| -> Vec<MidiEvent> {
        std::iter::from_fn(|| notes_rx.pop().ok().map(|n| n.1)).collect()
    };
    assert_eq!(played(&mut notes_rx), [], "pad notes do not play");
    let send = |midi: &Midi, d: &[u8]| on_message(&mut midi.sink.lock().unwrap(), d);
    // Keys on channel 10, a pad's note on channel 1, a pad's note-off: as before.
    send(&midi, &[0x99, 60, 90]);
    send(&midi, &[0x90, 40, 90]);
    send(&midi, &[0x89, 40, 0]);
    let on = |ch, note| MidiEvent::new(Source::Controller, ch, KeyEvent::On { note, velocity: 90 });
    assert_eq!(
        played(&mut notes_rx),
        [
            on(9, 60),
            on(0, 40),
            MidiEvent::new(Source::Controller, 9, KeyEvent::Off { note: 40 })
        ]
    );
    // No KeyLab, or no cues: the pads play.
    midi.port = None;
    midi.sync_pads(&state, &UiState::default());
    pad(&midi, 1);
    midi.port = Some("KL Essential 49 mk3 MIDI 24:0".into());
    midi.sync_pads(&default_patch(), &UiState::default());
    pad(&midi, 1);
    let pad1 = MidiEvent::new(
        Source::Controller,
        9,
        KeyEvent::On {
            note: 40,
            velocity: 100,
        },
    );
    assert_eq!(played(&mut notes_rx), [pad1, pad1]);
}

/// Any controller's note learned to a cue button, through the real input path with no
/// built-in pads: the note-on a button learns does not play and is stored as a note; then it
/// launches its cue, the same note within the double-tap window jumps; it never plays, other
/// notes do.
#[test]
fn a_learned_note_launches_its_cue_and_does_not_play() {
    use kabl_engine::runtime::ToAudio;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/cue-macros");
    let editor = PatchEditor::from_log(kabl_core::load(&dir).unwrap());
    let state = editor.state().clone();
    let module = *state
        .modules
        .iter()
        .find(|(_, m)| m.kind == "cues")
        .unwrap()
        .0;
    let collector = Collector::new();
    let (tx, mut audio_rx) = rtrb::RingBuffer::new(control::QUEUE);
    let delivery = Delivery::new(
        Some(tx),
        collector.handle(),
        Arc::new(Feedback::default()),
        48000.0,
        8,
        Some(&state),
    );
    let mut ui = UiState::default();
    ui.learn = Some((module, "btn.cue.2".into()));
    let (notes, mut notes_rx) = rtrb::RingBuffer::<Note>::new(64);
    let (midi, cc_rx, taps_rx) = Midi::new(notes);
    midi.sync_pads(&state, &ui);
    let core = Arc::new(Mutex::new(Core {
        editor,
        ui,
        delivery,
        latency: None,
        progress: None,
        record_finish: None,
        record_dir: String::new(),
        record_last: None,
        cc_cutoff: f64::NEG_INFINITY,
        stale_cc: 0,
    }));
    let stop = Arc::new(AtomicBool::new(false));
    let (pump_core, pump_stop) = (core.clone(), stop.clone());
    let pump_thread = std::thread::spawn(move || {
        pump(
            pump_core,
            cc_rx,
            taps_rx,
            pump_stop,
            egui::Context::default(),
            None,
        )
    });
    let send = |d: &[u8]| on_message(&mut midi.sink.lock().unwrap(), d);
    let mut sent = |count: usize| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut out = Vec::new();
        while out.len() < count && std::time::Instant::now() < deadline {
            match audio_rx.pop() {
                Ok(ToAudio::Command(c)) => out.push(c),
                Ok(_) => {}
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(2)),
            }
        }
        out
    };

    send(&[0x92, 50, 100]);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while core.lock().unwrap().ui.learn.is_some() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    {
        let c = core.lock().unwrap();
        let learned = kabl_ui::perform::button_mapping(c.editor.state(), module, "cue.2");
        assert_eq!(learned, Some(kabl_ui::perform::Button::Note(2, 50)));
        midi.sync_pads(c.editor.state(), &c.ui);
    }
    type Launch = fn(
        &mut Vec<kabl_engine::patch_engine::Command>,
        &kabl_core::PatchState,
        kabl_core::ModuleId,
        usize,
    ) -> Result<(), String>;
    let want = |f: Launch| {
        let mut out = Vec::new();
        f(&mut out, &state, module, 2).unwrap();
        out
    };
    send(&[0x92, 50, 100]);
    assert_eq!(sent(1), want(kabl_ui::cues::launch), "a launch as a click");
    send(&[0x92, 50, 100]);
    assert_eq!(sent(1), want(kabl_ui::cues::jump), "again at once: a jump");
    send(&[0x82, 50, 0]);
    send(&[0x92, 51, 100]);
    stop.store(true, Ordering::Release);
    pump_thread.thread().unpark();
    pump_thread.join().unwrap();
    let played: Vec<_> = std::iter::from_fn(|| notes_rx.pop().ok().map(|n| n.1)).collect();
    assert_eq!(
        played,
        [
            MidiEvent::new(Source::Controller, 2, KeyEvent::Off { note: 50 }),
            MidiEvent::new(
                Source::Controller,
                2,
                KeyEvent::On {
                    note: 51,
                    velocity: 100
                }
            )
        ],
        "the learned note's note-ons do not play; its note-off and other notes do"
    );
}

/// A KeyLab on a cues module with part groups, through the real input path: what each note-on
/// becomes, run as the control thread runs it (`session::pump`); the cue it launched, if any.
struct PadRig {
    editor: PatchEditor,
    ui: UiState,
    last: kabl_ui::perform::LastTap,
    id: kabl_core::ModuleId,
    midi: Midi,
    taps: TapQueue,
    notes: rtrb::Consumer<Note>,
    now: f64,
}

impl PadRig {
    /// A clock, a sequencer, a cues module with `groups` part groups and `cues` cues, the
    /// first `in_group` of them in group 1, and a KeyLab connected.
    fn new(groups: usize, cues: usize, in_group: usize) -> Self {
        let mut editor = PatchEditor::new();
        let at = kabl_core::Vec2 { x: 0.0, y: 0.0 };
        editor.add_module("clock", at);
        editor.add_module("seq", at);
        let id = editor.add_module("cues", at);
        for _ in 0..groups {
            kabl_ui::cues::add_group(&mut editor, id).unwrap();
        }
        for i in 0..cues {
            let n = kabl_ui::cues::add(&mut editor, id, &|_| 0).unwrap();
            if i < in_group {
                kabl_ui::cues::set_group(&mut editor, id, n, 1);
            }
        }
        let (notes, notes_rx) = rtrb::RingBuffer::<Note>::new(64);
        let (mut midi, _cc, taps) = Midi::new(notes);
        midi.port = Some("KL Essential 49 mk3 MIDI 24:0".into());
        let r = PadRig {
            editor,
            ui: UiState::default(),
            last: None,
            id,
            midi,
            taps,
            notes: notes_rx,
            now: 0.0,
        };
        r.sync();
        r
    }

    fn sync(&self) {
        self.midi.sync_pads(self.editor.state(), &self.ui);
    }

    /// A note-on on `(channel, note)` a second after the last, through `on_message` and the
    /// taps it queued.
    fn press(&mut self, ch: u8, note: u8) -> (Vec<Tap>, Option<usize>) {
        on_message(&mut self.midi.sink.lock().unwrap(), &[0x90 | ch, note, 100]);
        self.now += 1.0;
        self.ui.last_cue.clear();
        let mut taps = Vec::new();
        while let Ok((tap, _)) = self.taps.pop() {
            taps.push(tap);
            match tap {
                Tap::Pad(p) => kabl_ui::perform::tap_cue(
                    &self.editor,
                    &mut self.ui,
                    &mut self.last,
                    p,
                    self.now,
                ),
                Tap::Note(ch, n) => kabl_ui::perform::note_on(
                    &mut self.editor,
                    &mut self.ui,
                    &mut self.last,
                    (ch, n),
                    self.now,
                ),
                Tap::Line => panic!("no Shape here"),
            }
        }
        self.sync();
        (taps, self.ui.last_cue.get(&self.id).copied())
    }

    /// Learns `btn.cue.<n>` from a note-on on `(channel, note)`.
    fn learn(&mut self, n: usize, ch: u8, note: u8) {
        self.ui.learn = Some((self.id, format!("btn.cue.{n}")));
        self.sync();
        assert_eq!(self.press(ch, note), (vec![Tap::Note(ch, note)], None));
        assert_eq!(self.ui.learn, None);
        assert!(self.ui.last_message.take().is_some(), "a learn says so");
        assert_eq!(
            kabl_ui::perform::button_mapping(self.editor.state(), self.id, &format!("cue.{n}")),
            Some(kabl_ui::perform::Button::Note(ch, note))
        );
    }

    fn played(&mut self) -> usize {
        std::iter::from_fn(|| self.notes.pop().ok()).count()
    }
}

/// `btn.cue.<N>` learns and launches past cue 8, up to 32; once its cue is deleted the note
/// does nothing.
#[test]
fn cue_buttons_learn_and_launch_up_to_cue_32() {
    let mut r = PadRig::new(0, 32, 0);
    r.learn(9, 2, 60);
    r.learn(32, 2, 61);
    assert_eq!(r.press(2, 60), (vec![Tap::Note(2, 60)], Some(9)));
    assert_eq!(r.press(2, 61), (vec![Tap::Note(2, 61)], Some(32)));
    assert_eq!(r.ui.last_message, None);
    kabl_ui::cues::delete(&mut r.editor, r.id, 32);
    assert_eq!(r.press(2, 61), (vec![Tap::Note(2, 61)], None));
    assert_eq!(r.ui.last_message, None);
    assert_eq!(r.played(), 0, "button notes do not play");
}

/// A note learned to a cue button on a default pad's note launches its cue alone: the pad's own
/// cue does not also fire, and the other pads still do.
#[test]
fn a_learned_note_on_a_default_pad_wins() {
    // Group 1 holds cues 1-2, sections are 3-6: bank A pad 1 = cue 3, bank B pad 1 = cue 1.
    let mut r = PadRig::new(1, 6, 2);
    assert_eq!(r.press(9, 40), (vec![Tap::Pad(1)], Some(3)));
    assert_eq!(r.press(9, 48), (vec![Tap::Pad(9)], Some(1)));
    r.learn(6, 9, 40);
    r.learn(5, 9, 48);
    assert_eq!(r.press(9, 40), (vec![Tap::Note(9, 40)], Some(6)));
    assert_eq!(r.press(9, 48), (vec![Tap::Note(9, 48)], Some(5)));
    assert_eq!(r.press(9, 41), (vec![Tap::Pad(2)], Some(4)));
    assert_eq!(r.press(9, 49), (vec![Tap::Pad(10)], Some(2)));
    assert_eq!(r.played(), 0, "pad and button notes do not play");
}

/// Bank B set to Cues on a patch with no part groups is taken as a pad, as bank A's empty pads
/// are, and launches nothing.
#[test]
fn bank_b_on_a_flat_patch_launches_nothing() {
    let mut r = PadRig::new(0, 8, 0);
    kabl_ui::cues::set_pads_launch(&mut r.editor, r.id, 1, true);
    r.sync();
    for note in [48, 49, 50, 51, 44, 45, 46, 47] {
        let (taps, cue) = r.press(9, note);
        assert_eq!(taps.len(), 1);
        assert_eq!(cue, None, "note {note}");
        assert!(r.ui.launches.is_empty());
    }
    assert_eq!(r.press(9, 36), (vec![Tap::Pad(5)], Some(5)));
}

/// A flat patch with cues and no stored pad modes: bank B's notes play the patch, on their
/// channel with their velocity, note-offs too, and bank A still launches cues.
#[test]
fn bank_b_on_a_flat_patch_plays_notes_by_default() {
    let mut r = PadRig::new(0, 8, 0);
    for note in [48, 49, 50, 51, 44, 45, 46, 47] {
        assert_eq!(r.press(9, note), (vec![], None), "note {note}");
        on_message(&mut r.midi.sink.lock().unwrap(), &[0x89, note, 0]);
        let played: Vec<_> = std::iter::from_fn(|| r.notes.pop().ok().map(|n| n.1)).collect();
        assert_eq!(
            played,
            [
                MidiEvent::new(
                    Source::Controller,
                    9,
                    KeyEvent::On {
                        note,
                        velocity: 100
                    }
                ),
                MidiEvent::new(Source::Controller, 9, KeyEvent::Off { note }),
            ]
        );
    }
    assert!(r.ui.launches.is_empty());
    assert_eq!(r.press(9, 40), (vec![Tap::Pad(1)], Some(1)));
    assert_eq!(r.played(), 0, "bank A does not play");
}

/// A pad held while its bank's mode changes still gets its note-off: a note started in Notes
/// ends after the bank goes to Cues, and a pad pressed in Cues and released in Notes sends a
/// note-off that ends nothing.
#[test]
fn a_mode_change_while_a_pad_is_held_leaves_no_stuck_note() {
    let off = |note| MidiEvent::new(Source::Controller, 9, KeyEvent::Off { note });
    let mut r = PadRig::new(1, 4, 2);
    kabl_ui::cues::set_pads_launch(&mut r.editor, r.id, 1, false);
    r.sync();
    assert_eq!(r.press(9, 48), (vec![], None));
    kabl_ui::cues::set_pads_launch(&mut r.editor, r.id, 1, true);
    r.sync();
    on_message(&mut r.midi.sink.lock().unwrap(), &[0x89, 48, 0]);
    let played: Vec<_> = std::iter::from_fn(|| r.notes.pop().ok().map(|n| n.1)).collect();
    assert_eq!(played.len(), 2);
    assert_eq!(played[1], off(48), "the held note ends");

    assert_eq!(r.press(9, 49), (vec![Tap::Pad(10)], Some(2)));
    kabl_ui::cues::set_pads_launch(&mut r.editor, r.id, 1, false);
    r.sync();
    on_message(&mut r.midi.sink.lock().unwrap(), &[0x89, 49, 0]);
    let played: Vec<_> = std::iter::from_fn(|| r.notes.pop().ok().map(|n| n.1)).collect();
    assert_eq!(played, [off(49)]);
}

/// A keyboard that plays a Shape whose line is read.
fn shape_engine(
    sample_rate: f32,
) -> (
    Collector,
    kabl_core::PatchState,
    kabl_engine::patch_engine::PatchEngine,
) {
    use kabl_engine::facetap::{FaceTarget, FaceTargets};
    use kabl_engine::patch_engine::PatchEngine;
    let mut state = kabl_core::PatchState::new();
    for (id, kind) in [(1, "midi.in"), (2, "shape")] {
        let m = kabl_core::ModuleState {
            kind: kind.into(),
            pos: kabl_core::Vec2 { x: 0.0, y: 0.0 },
            params: Default::default(),
        };
        state.modules.insert(id, m);
    }
    let port = |id, port: &str| kabl_core::PortRef::Module {
        id,
        port: port.into(),
    };
    let gate = kabl_core::CableState {
        from: port(1, "gate"),
        to: port(2, "gate"),
        params: Default::default(),
        steps: Vec::new(),
    };
    state.cables.insert(1, gate);
    let collector = Collector::new();
    let mut engine = PatchEngine::new(&collector.handle(), &state, sample_rate, 1).unwrap();
    let shape = FaceTarget {
        module: 2,
        port: 0,
        kind: "shape",
        view: true,
    };
    engine.face_taps(Some(FaceTargets::new(1, &[shape])));
    (collector, state, engine)
}

/// `KABL_LINE_FILE`: the figures from known arrivals, reports and ends of passes. A note a newer
/// one replaced is skipped, not late, and a report that still shows a counted note adds nothing.
#[test]
fn the_time_from_a_key_to_its_line_counts_each_note_once() {
    let (_collector, state, mut engine) = shape_engine(48000.0);
    let on = KeyEvent::On {
        note: 60,
        velocity: 100,
    };
    engine.key_at(MidiEvent::new(Source::Controller, 0, on), 0);
    // A real report of a sounding Shape; the test then sets how long ago the note began.
    let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
    let mut report = (0..100)
        .find_map(|_| {
            engine.process_block(&mut l, &mut r);
            engine.take_face_report()
        })
        .unwrap();
    assert!(report.entries[0].view_valid);

    let mut line = LineLatency::new(String::new());
    let mut pass = |arrivals: &[f64], began: f64, end: f64, shown: bool| {
        for &a in arrivals {
            line.note(a);
        }
        // Read 4 ms before the pass ends, 6 ms after its window ended, in callbacks of 5 ms.
        report.entries[0].position = (end - 0.004 - 0.006 - began) as f32;
        line.report(&state, &report, end - 0.004, 0.006, 0.005);
        line.pass_end(shown, end);
        line.line()
    };
    // Ten notes a second apart, 10, 20 ... 100 ms late, each painted twice.
    for i in 1..=10 {
        let (at, late) = (i as f64, i as f64 / 100.0);
        pass(&[at], at + 0.001, at + late, true);
        pass(&[], at + 0.001, at + late + 0.03, true);
    }
    // The next note has arrived but the line is still the one before it: it waits.
    assert_eq!(
        pass(&[20.0], 10.001, 20.01, true),
        "key to line: 10 notes · p50 50.00 ms · p90 90.00 ms · p99 100.00 ms · max 100.00 ms \
         · 0 skipped · 1 waiting"
    );
    // Two more, and the line of the last: the first two were never seen.
    assert_eq!(
        pass(&[20.05, 20.1], 20.101, 20.22, true),
        "key to line: 13 notes · p50 60.00 ms · p90 100.00 ms · p99 120.00 ms · max 120.00 ms \
         · 2 skipped · 0 waiting"
    );
    // Scrolled away before its line was seen: not counted.
    assert!(pass(&[30.0], 20.101, 30.01, false).contains(": 13 notes"));
    assert!(pass(&[], 30.001, 40.0, true).contains(": 13 notes"));
    // A computer key counts from the start of the pass that read it.
    line.pass_start(50.0);
    line.key();
    line.pass_end(true, 50.01);
    report.entries[0].position = 0.1;
    line.report(&state, &report, 50.12, 0.01, 0.005);
    line.pass_end(true, 50.125);
    assert!(line.line().contains("14 notes"), "{}", line.line());
    assert!(line.line().contains("max 125.00 ms"), "{}", line.line());
}

/// The UI can be 100 ms between two passes. Every report made meanwhile waits for it, also at a
/// Shape's faster rate.
#[test]
fn a_ui_pass_every_100_ms_reads_every_face_report() {
    for rate in [44100.0, 48000.0, 96000.0] {
        let (_collector, _, mut engine) = shape_engine(rate);
        let (mut tx, mut rx) = rtrb::RingBuffer::new(FACE_QUEUE);
        let (mut l, mut r) = ([0.0; 64], [0.0; 64]);
        let (mut made, mut read, mut pass) = (0, 0, 0.1);
        for block in 1..=(rate as usize * 2 / 64) {
            engine.process_block(&mut l, &mut r);
            if let Some(report) = engine.take_face_report() {
                made += 1;
                assert!(tx.push(report).is_ok(), "report {made} lost at {rate} Hz");
            }
            if (block * 64) as f32 / rate >= pass {
                pass += 0.1;
                read += std::iter::from_fn(|| rx.pop().ok()).count();
            }
        }
        assert!(read > 140, "{read} reports in 2 s at {rate} Hz");
    }
}

/// A rack with a module of `kind` after a few frames with the audio on, and its egui context.
fn drawn(midi: &Midi, kind: &str) -> (egui::Context, PatchEditor, UiState) {
    let m = kabl_core::ModuleState {
        kind: kind.into(),
        pos: kabl_core::Vec2 { x: 0.0, y: 0.0 },
        params: Default::default(),
    };
    let mut state = kabl_core::PatchState::new();
    state.modules.insert(1, m);
    let mut editor = PatchEditor::seed_from(&state);
    let mut ui_state = UiState::default();
    ui_state.inspect.audio = true;
    let ctx = egui::Context::default();
    for i in 0..5 {
        let size = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(size),
            time: Some(i as f64 / 60.0),
            ..Default::default()
        });
        let root = egui::UiBuilder::new().max_rect(size);
        let mut ui = egui::Ui::new(ctx.clone(), egui::Id::new("root"), root);
        kabl_ui::show(&mut editor, &mut ui_state, &mut ui);
        let _ = ctx.end_pass();
    }
    midi.sync_pads(editor.state(), &ui_state);
    midi.sink.lock().unwrap().ctx = Some(ctx.clone());
    (ctx, editor, ui_state)
}

/// The line moves with the note, so a note does not wait for the next look at an idle rack. Only
/// a note-on with a Shape on the screen does it, and the MIDI thread never waits for egui.
#[test]
fn a_midi_note_wakes_the_editor_when_a_shape_is_shown() {
    use std::time::Duration;
    let wakes = |kind: &str, msg: &'static [u8]| {
        let (notes, mut notes_rx) = rtrb::RingBuffer::<Note>::new(64);
        let (midi, cc_rx, taps_rx) = Midi::new(notes);
        let (ctx, editor, ui) = drawn(&midi, kind);
        let collector = Collector::new();
        let delivery = Delivery::new(
            None,
            collector.handle(),
            Arc::new(Feedback::default()),
            48000.0,
            1,
            None,
        );
        let core = Arc::new(Mutex::new(Core {
            editor,
            ui,
            delivery,
            latency: None,
            progress: None,
            record_finish: None,
            record_dir: String::new(),
            record_last: None,
            cc_cutoff: f64::NEG_INFINITY,
            stale_cc: 0,
        }));
        let (woken, wake) = std::sync::mpsc::channel();
        ctx.set_request_repaint_callback(move |_| {
            let _ = woken.send(());
        });
        let stop = Arc::new(AtomicBool::new(false));
        let (stop2, ctx2) = (stop.clone(), ctx.clone());
        let pump_thread = std::thread::spawn(move || pump(core, cc_rx, taps_rx, stop2, ctx2, None));
        midi.sink.lock().unwrap().pump = Some(pump_thread.thread().clone());
        // egui is busy, as it is while it draws: the MIDI thread gets through all the same.
        let sink = midi.sink.clone();
        let (done, through) = std::sync::mpsc::channel();
        ctx.input(|_| {
            std::thread::spawn(move || {
                on_message(&mut sink.lock().unwrap(), msg);
                let _ = done.send(());
            });
            let through = through.recv_timeout(Duration::from_secs(5));
            assert!(through.is_ok(), "the MIDI thread waited for egui");
        });
        assert!(notes_rx.pop().is_ok(), "the note goes to the audio thread");
        let wake = wake.recv_timeout(Duration::from_millis(500)).is_ok();
        stop.store(true, Ordering::Release);
        pump_thread.join().unwrap();
        wake
    };
    assert!(wakes("shape", &[0x90, 60, 100]), "a note asks for a frame");
    assert!(!wakes("shape", &[0x80, 60, 0]), "a note-off does not");
    assert!(!wakes("osc.wt", &[0x90, 60, 100]), "no Shape in view");
}

/// The options named in the app's sources and in the log's, outside the table and the tests.
fn options_read() -> std::collections::BTreeSet<String> {
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = std::fs::read_dir(ui.join("src/app"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| !p.ends_with("tests.rs"))
        .collect();
    let crates = ui.parent().unwrap();
    files.push(crates.join("standalone/src/applog.rs"));
    let mut read = std::collections::BTreeSet::new();
    for file in files {
        let mut source = std::fs::read_to_string(&file).unwrap();
        if let Some(table) = source.find("const OPTIONS") {
            let end = table + source[table..].find("\n];").unwrap();
            source.replace_range(table..end, "");
        }
        let code = source.split("#[cfg(test)]\nmod tests {").next().unwrap();
        for quoted in code.split("\"--").skip(1) {
            let name = quoted.split('"').next().unwrap();
            // Empty is the `starts_with("--")` of the check itself.
            if !name.is_empty() {
                read.insert(format!("--{name}"));
            }
        }
    }
    read
}

#[test]
fn every_option_read_is_in_the_help() {
    let listed = OPTIONS.iter().map(|o| o.0.to_string()).collect();
    // Both ways: an unlisted option fails, and so does a scan that no longer finds the readers.
    assert_eq!(options_read(), listed);
    for (name, ..) in OPTIONS {
        assert!(options_text().contains(&format!("  {name} ")), "{name}");
    }
}

#[test]
fn unknown_options_are_refused_and_known_ones_are_not() {
    let check = |rest: &[&str]| {
        let args: Vec<String> = std::iter::once("kabl-ui")
            .chain(rest.iter().copied())
            .map(String::from)
            .collect();
        check_args(&args)
    };
    for switch in ["--perform", "--browser", "--input", "--no-rt"] {
        assert_eq!(check(&[switch]), ArgsCheck::Run, "{switch}");
    }
    for option in [
        "--patch",
        "--size",
        "--midi",
        "--rate",
        "--frames",
        "--record-dir",
        "--log-level",
    ] {
        assert_eq!(check(&[option, "x"]), ArgsCheck::Run, "{option}");
        // A value that is missing is left to the app, as before.
        assert_eq!(check(&[option]), ArgsCheck::Run, "{option}");
    }
    let hepl = ArgsCheck::Unknown("--hepl".into());
    assert_eq!(check(&["--hepl"]), hepl);
    assert_eq!(check(&["--no-rt", "--hepl"]), hepl);
    assert_eq!(check(&["--rate", "--hepl"]), hepl);
    assert_eq!(check(&["-x"]), ArgsCheck::Unknown("-x".into()));
    assert_eq!(check(&["song.kabl", "-psn_0_12345"]), ArgsCheck::Run);
    assert_eq!(check(&["--midi", "-odd name"]), ArgsCheck::Run);
    assert_eq!(check(&["--help"]), ArgsCheck::Help);
    assert_eq!(check(&["-h"]), ArgsCheck::Help);
    assert_eq!(check(&["--patch", "--help"]), ArgsCheck::Help);
    assert_eq!(check(&["--hepl", "--help"]), ArgsCheck::Help);
}

#[test]
fn only_windows_opens_on_an_unknown_option() {
    let args = |a: &str| vec!["kabl-ui".to_string(), a.to_string()];
    assert_eq!(
        answer(&args("--hepl"), true),
        Answer::Open(Some("--hepl".into()))
    );
    assert!(matches!(answer(&args("--hepl"), false), Answer::Exit(2, _)));
    for windows in [true, false] {
        assert!(matches!(
            answer(&args("--help"), windows),
            Answer::Exit(0, _)
        ));
        assert_eq!(answer(&args("--no-rt"), windows), Answer::Open(None));
    }
}
