//! The shared document core, the audio phase, the control thread (`pump`) and the compile notice.

use super::*;

use kabl_engine::runtime::Feedback;
use kabl_ui::control::{self, Delivery};
use kabl_ui::{record, PatchEditor, UiState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The document, the UI state and the control side of the audio queues: one lock, taken by
/// the UI for a frame and by the control thread for MIDI CCs and retries, never by audio.
pub(crate) struct Core {
    pub(crate) editor: PatchEditor,
    pub(crate) ui: UiState,
    pub(crate) delivery: Delivery,
    /// `KABL_LATENCY_FILE` only.
    pub(crate) latency: Option<Latency>,
    pub(crate) progress: Option<Progress>,
    pub(crate) record_finish: Option<std::thread::JoinHandle<record::Recorder>>,
    pub(crate) record_dir: String,
    pub(crate) record_last: Option<record::Outcome>,
    /// CCs queued before the most recent retry boundary must not apply afterward.
    pub(crate) cc_cutoff: f64,
    pub(crate) stale_cc: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AudioPhase {
    Starting,
    Running,
    Stalled,
    Failed,
    Restarting,
    Unavailable,
}

/// The control thread: applies MIDI CCs (mappings, pickup, buttons) and cue pad taps, and
/// retries whatever waits for the audio queue, and lets go of a line whose window stopped
/// drawing, without an editor frame. It wakes the editor for a note that moves Shape's line,
/// since asking egui can take as long as it draws. Woken by the MIDI input
/// for each CC or tap, and every few milliseconds while something waits.
pub(crate) fn pump(
    core: Arc<Mutex<Core>>,
    mut cc: rtrb::Consumer<((u8, u8, u8), f64)>,
    mut taps: TapQueue,
    stop: Arc<AtomicBool>,
    ctx: egui::Context,
    line: Option<Arc<Mutex<LineLatency>>>,
) {
    let mut events = Vec::with_capacity(64);
    let mut fresh = Vec::with_capacity(64);
    let mut tapped = Vec::with_capacity(8);
    let mut last_tap = None;
    while !stop.load(Ordering::Acquire) {
        std::thread::park_timeout(std::time::Duration::from_millis(5));
        events.clear();
        while let Ok((e, t)) = cc.pop() {
            events.push((e, t));
        }
        tapped.clear();
        let mut played = false;
        while let Ok((tap, at)) = taps.pop() {
            if tap != Tap::Line {
                tapped.push((tap, at));
            } else if ctx.input(|i| i.viewport().visible()) != Some(false) {
                played = true;
                if let Some(l) = &line {
                    l.lock().unwrap().note(at);
                }
            }
        }
        let Ok(mut c) = core.lock() else {
            return;
        };
        if played {
            c.ui.note_played(ctx.input(|i| i.time));
            ctx.request_repaint();
        }
        let (discarded, arrived) = fresh_cc(&events, c.cc_cutoff, &mut fresh);
        c.stale_cc += discarded as u64;
        if discarded > 0 {
            log::info!(target: "midi", "discarded {discarded} CC events queued before audio retry");
        }
        if let Some(p) = c.progress.as_mut() {
            p.observe();
            if p.failure.is_some() && c.record_finish.is_none() {
                if let Some(mut rec) = c.ui.recorder.take() {
                    c.record_dir = rec.dir.clone();
                    if rec.recording() {
                        c.record_finish = Some(std::thread::spawn(move || {
                            rec.stop_interrupted();
                            rec
                        }));
                    } else {
                        c.record_last = rec.last.take();
                    }
                }
            }
        }
        let Core {
            editor,
            ui,
            delivery,
            latency,
            progress,
            record_finish: _,
            record_dir: _,
            record_last: _,
            cc_cutoff: _,
            stale_cc: _,
        } = &mut *c;
        kabl_ui::perform::rearm(ui, clock_s());
        for &(tap, at) in &tapped {
            match tap {
                Tap::Pad(n) => kabl_ui::perform::tap_cue(editor, ui, &mut last_tap, n, at),
                Tap::Note(ch, n) => {
                    kabl_ui::perform::note_on(editor, ui, &mut last_tap, (ch, n), at)
                }
                Tap::Line => {}
            }
        }
        // A minimised or covered window draws no frame that would let go of Shape's line.
        if !fresh.is_empty() || !tapped.is_empty() || ui.hand_abandoned() {
            let starting = progress
                .as_ref()
                .is_some_and(|p| p.failure.is_none() && p.gate.load(Ordering::Relaxed) != u64::MAX);
            if starting {
                progress.as_ref().unwrap().gate.store(0, Ordering::Relaxed);
            }
            let before = delivery.rev();
            control::midi(editor, ui, delivery, &fresh, clock_s());
            if starting {
                progress.as_ref().unwrap().gate.store(
                    if delivery.compile_error.is_none() {
                        delivery.rev()
                    } else {
                        0
                    },
                    Ordering::Relaxed,
                );
            }
            if let Some(l) = latency.as_mut().filter(|_| delivery.rev() > before) {
                l.waiting.push_back((delivery.rev(), arrived));
            }
        } else if delivery.waiting() > 0 {
            delivery.flush();
        }
    }
}

pub(crate) fn fresh_cc(
    events: &[((u8, u8, u8), f64)],
    cutoff: f64,
    output: &mut Vec<(u8, u8, u8)>,
) -> (usize, f64) {
    output.clear();
    let mut arrived = f64::MAX;
    for &(event, at) in events {
        if at > cutoff {
            output.push(event);
            arrived = arrived.min(at);
        }
    }
    (events.len() - output.len(), arrived)
}

/// Scheduled, compiled and acknowledged graphs are distinct UI observations.
pub(crate) struct CompileNotice {
    pub(crate) generation: u64,
    pub(crate) error: Option<String>,
    pub(crate) graphs: u64,
    pub(crate) awaiting_rev: Option<u64>,
}

impl CompileNotice {
    pub(crate) fn new(delivery: &Delivery) -> Self {
        Self {
            generation: delivery.generation,
            error: delivery.compile_error.clone(),
            graphs: delivery.counts.graphs,
            awaiting_rev: None,
        }
    }

    /// Returns whether inspection needs rebuilding. A failed audio phase owns its actionable
    /// status; a successful compile is not described as playing until the callback accepts it.
    pub(crate) fn observe(
        &mut self,
        phase: AudioPhase,
        status: &mut String,
        delivery: &Delivery,
    ) -> bool {
        let generation_changed = self.generation != delivery.generation;
        let error_changed = self.error != delivery.compile_error;
        let graphs_changed = self.graphs != delivery.counts.graphs;
        let changed = generation_changed || error_changed || graphs_changed;
        if changed {
            self.generation = delivery.generation;
            self.error = delivery.compile_error.clone();
            self.graphs = delivery.counts.graphs;
            if phase == AudioPhase::Running {
                if let Some(error) = &delivery.compile_error {
                    *status = format!("recompile failed: {error}");
                    self.awaiting_rev = None;
                } else if graphs_changed {
                    *status = "audio running · current graph queued".into();
                    self.awaiting_rev = Some(delivery.rev());
                } else if generation_changed {
                    *status = "audio running · compiling current document".into();
                    self.awaiting_rev = None;
                }
            } else {
                self.awaiting_rev = None;
            }
        }
        if phase == AudioPhase::Running
            && self
                .awaiting_rev
                .is_some_and(|rev| Feedback::get(&delivery.feedback.applied_rev) >= rev)
        {
            *status = "audio running · current graph installed".into();
            self.awaiting_rev = None;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, Event, PointerButton, RawInput, Rect};
    use kabl_engine::patch_engine::Command;
    use kabl_engine::runtime::ToAudio;

    /// The window is minimised with the button down on Shape's line: no frame and no delivery
    /// from the UI follows, no MIDI arrives, and the control thread alone lets go.
    #[test]
    fn a_minimised_window_lets_go_of_the_line() {
        let mut editor = PatchEditor::seed_from(&Default::default());
        let shape = editor.add_module("shape", kabl_core::Vec2 { x: 300.0, y: 0.0 });
        editor.take_dirty();
        let mut ui = UiState::default();
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(1440.0, 900.0));
        let frame = |editor: &mut PatchEditor, ui: &mut UiState, events| {
            ctx.begin_pass(RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            });
            let builder = egui::UiBuilder::new().max_rect(screen);
            let mut root = egui::Ui::new(ctx.clone(), egui::Id::new("root"), builder);
            kabl_ui::show(editor, ui, &mut root);
            let _ = ctx.end_pass();
        };
        for _ in 0..3 {
            frame(&mut editor, &mut ui, Vec::new());
        }
        (ui.zoom, ui.pan) = (1.0, egui::Vec2::ZERO);
        for _ in 0..2 {
            frame(&mut editor, &mut ui, Vec::new());
        }
        let pos = ui.hits[&format!("shape-line:{shape}")].center();
        frame(&mut editor, &mut ui, vec![Event::PointerMoved(pos)]);
        let press = Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        };
        frame(&mut editor, &mut ui, vec![press]);

        let (tx, mut audio) = rtrb::RingBuffer::new(control::QUEUE);
        let collector = basedrop::Collector::new();
        let mut delivery = Delivery::new(
            Some(tx),
            collector.handle(),
            Arc::new(Feedback::default()),
            48000.0,
            8,
            Some(editor.state()),
        );
        control::deliver(&mut editor, &mut ui, &mut delivery);
        let mut next_push = || loop {
            match audio.pop() {
                Ok(ToAudio::Command(Command::Push { module, at })) => {
                    assert_eq!(module, shape);
                    return Some(at.is_some());
                }
                Ok(_) => {}
                Err(_) => return None,
            }
        };
        assert_eq!(next_push(), Some(true), "held");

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
        let (_cc, cc_rx) = rtrb::RingBuffer::new(1);
        let (_taps, taps_rx) = rtrb::RingBuffer::new(1);
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::spawn({
            let (core, stop) = (core.clone(), stop.clone());
            move || pump(core, cc_rx, taps_rx, stop, egui::Context::default(), None)
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut push = None;
        while push.is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
            push = next_push();
        }
        stop.store(true, Ordering::Release);
        thread.join().unwrap();
        assert_eq!(push, Some(false), "let go");
        assert_eq!(next_push(), None, "once");
    }
}
