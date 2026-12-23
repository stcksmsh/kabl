//! The editor's own notes (the key strip, `kabl_ui::keys`) into the audio path: a small ring
//! from the UI thread, merged with the host's MIDI at the start of each block. They play as a
//! controller on channel 1, a source of their own, so a host note-off never ends a note the
//! strip holds and the other way round.

use crate::{Control, Instrument};
use clap_sys::events::{clap_event_note, CLAP_EVENT_NOTE_ON};
use kabl_engine::keyboard::{KeyEvent, MidiEvent, Source};
use kabl_engine::timeline::Timeline;
use kabl_ui::perform::NoteButtons;
use std::sync::atomic::{AtomicBool, Ordering};

/// Events the ring holds; the strip makes a handful per frame.
pub const CAPACITY: usize = 256;

pub fn ring() -> (rtrb::Producer<KeyEvent>, rtrb::Consumer<KeyEvent>) {
    rtrb::RingBuffer::new(CAPACITY)
}

/// UI thread: what the editor's keys played this frame. What does not fit (the audio thread
/// is not running) waits for the next frame, so no note-off is lost.
pub fn send(tx: &mut rtrb::Producer<KeyEvent>, view: &mut kabl_ui::UiState) {
    let n = view.keys.out.len().min(tx.slots());
    for e in view.keys.out.drain(..n) {
        tx.push(e).expect("checked free slots");
    }
}

/// UI thread: end every note of the editor's keys now. Nothing is queued for them: the audio
/// thread drops what is still in the ring (a note-on from a frame it never ran) and ends the
/// strip's source, so a full ring or a stalled audio thread cannot leave a note hanging.
pub fn reset(view: &mut kabl_ui::UiState, flag: &AtomicBool) {
    view.keys.all_off();
    view.keys.out.clear();
    flag.store(true, Ordering::Release);
}

/// Audio thread, no allocation: the queued notes at the start of this block.
pub fn merge(rx: &mut rtrb::Consumer<KeyEvent>, timeline: &mut Timeline, frames: usize) {
    for _ in 0..CAPACITY {
        let Ok(e) = rx.pop() else {
            break;
        };
        timeline.push(0, frames, MidiEvent::new(Source::Controller, 0, e));
    }
}

/// A CLAP note on or off on port 0 as MIDI bytes. Wildcard keys or channels (-1) name no
/// single note and are dropped; a note on keeps a velocity of at least 1, since velocity 0
/// would make it a note off.
pub(crate) fn clap_note_bytes(kind: u16, note: &clap_event_note) -> Option<[u8; 3]> {
    if note.port_index != 0 || !(0..16).contains(&note.channel) || !(0..128).contains(&note.key) {
        return None;
    }
    let velocity = (note.velocity.clamp(0.0, 1.0) * 127.0).round() as u8;
    let (status, velocity) = if kind == CLAP_EVENT_NOTE_ON {
        (0x90, velocity.max(1))
    } else {
        (0x80, velocity)
    };
    Some([status | note.channel as u8, note.key as u8, velocity])
}

/// CCs the control thread's queue had no room for: the newest value of each controller, so a
/// knob ends where it stopped however long the control thread was held up. Positions on the
/// way there may be skipped.
pub(crate) struct HeldCcs {
    values: [u8; 16 * 128],
    /// One bit per channel × 128 + CC.
    held: [u64; 32],
}

impl HeldCcs {
    pub(crate) fn new() -> Self {
        HeldCcs {
            values: [0; 16 * 128],
            held: [0; 32],
        }
    }

    /// Queues `bytes`, or holds it when the queue is full or an older value of the same
    /// controller still waits.
    fn send(&mut self, tx: &mut rtrb::Producer<[u8; 3]>, bytes: [u8; 3]) {
        let i = (bytes[0] & 15) as usize * 128 + (bytes[1] & 127) as usize;
        let (word, bit) = (i / 64, 1 << (i % 64));
        if self.held[word] & bit != 0 || tx.push(bytes).is_err() {
            self.values[i] = bytes[2];
            self.held[word] |= bit;
        }
    }

    /// Queues what waits, as far as there is room.
    fn flush(&mut self, tx: &mut rtrb::Producer<[u8; 3]>) {
        for (word, held) in self.held.iter_mut().enumerate() {
            while *held != 0 {
                let i = word * 64 + held.trailing_zeros() as usize;
                let cc = [0xB0 | (i / 128) as u8, (i % 128) as u8, self.values[i]];
                if tx.push(cc).is_err() {
                    return;
                }
                *held &= *held - 1;
            }
        }
    }
}

impl Instrument {
    /// Audio thread, no allocation: this block's host MIDI and the editor's key strip into
    /// the timeline; CCs, and note-ons that press buttons instead of playing, to the control
    /// thread.
    pub(crate) fn take_midi(&mut self, frames: usize) {
        if let Some(s) = &mut self.session {
            let s: &mut crate::Session = s;
            s.held_ccs.flush(&mut s.cc);
        }
        for _ in 0..1024 {
            let Ok((offset, bytes)) = self.midi.pop() else {
                break;
            };
            let button = self.shared.note_buttons.take(&bytes).is_some();
            let cc = bytes[0] & 0xF0 == 0xB0 && !matches!(bytes[1], 64 | 120 | 121 | 123);
            if let Some(s) = &mut self.session {
                let s: &mut crate::Session = s;
                if cc {
                    s.held_ccs.send(&mut s.cc, bytes);
                } else if button {
                    // A full queue drops the press: the control thread is behind.
                    let _ = s.cc.push(bytes);
                }
            }
            if button {
                continue;
            }
            if let Some(event) = MidiEvent::parse(Source::Host, &bytes) {
                self.timeline.push(offset as usize, frames, event);
            }
        }
        if self.shared.midi_overflow.swap(false, Ordering::Relaxed) {
            self.timeline.push(
                frames.saturating_sub(1),
                frames,
                MidiEvent::new(Source::Host, 0, KeyEvent::SourceLost),
            );
        }
        if self.shared.ui_notes_reset.swap(false, Ordering::Acquire) {
            for _ in 0..CAPACITY {
                if self.ui_notes.pop().is_err() {
                    break;
                }
            }
            self.timeline.push(
                0,
                frames,
                MidiEvent::new(Source::Controller, 0, KeyEvent::SourceLost),
            );
        }
        merge(&mut self.ui_notes, &mut self.timeline, frames);
    }
}

impl Control {
    /// Control thread: what `take_midi` passed on. CCs drive mappings and buttons, a button's
    /// note-on presses it (a cue's as a pad does), then `buttons` follows the patch and a
    /// pending learn. The host gives no port name, so learned notes are the plugin's pads.
    pub(crate) fn apply_midi(
        &mut self,
        buttons: &NoteButtons,
        last_tap: &mut kabl_ui::perform::LastTap,
        now: f64,
    ) {
        // Arrival order, so a note button and a CC button in one batch fire as played; a run
        // of CCs stays one call (a knob setup takes them together).
        let mut ccs = Vec::new();
        for _ in 0..256 {
            let Ok([status, a, b]) = self.cc.pop() else {
                break;
            };
            if status & 0xF0 == 0x90 {
                kabl_ui::perform::apply_cc(&mut self.editor, &mut self.view, &ccs, now);
                ccs.clear();
                kabl_ui::perform::note_on(
                    &mut self.editor,
                    &mut self.view,
                    last_tap,
                    (status & 15, a),
                    now,
                );
            } else {
                ccs.push((status & 15, a, b));
            }
        }
        kabl_ui::perform::apply_cc(&mut self.editor, &mut self.view, &ccs, now);
        buttons.sync(self.editor.state(), &self.view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::instrument;
    use crate::Control;
    use assert_no_alloc::assert_no_alloc;

    /// The editor's key strip plays through its own ring, merged with the host's MIDI in the
    /// audio thread without allocating; each source releases only its own notes.
    #[test]
    fn strip_notes_merge_with_host_midi() {
        let mut p = instrument();
        let (mut host, rx) = rtrb::RingBuffer::new(1024);
        p.midi = rx;
        host.push((0, [0x90, 60, 100])).unwrap();
        {
            let mut c = p.shared.control.lock().unwrap();
            let Control { view, ui_notes, .. } = &mut *c;
            view.keys.strip_to(Some(67));
            send(ui_notes, view);
            assert!(view.keys.out.is_empty());
        }
        let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
        let mut block = |p: &mut Instrument| {
            assert_no_alloc(|| {
                p.take_midi(256);
                p.render(&mut l, &mut r);
            });
            l.iter().map(|x| x.abs()).fold(0.0f32, f32::max)
        };
        let mut peak = 0.0f32;
        for _ in 0..8 {
            peak = peak.max(block(&mut p));
        }
        let held = |p: &Instrument| p.session.as_ref().unwrap().engine.keys().0;
        assert_eq!(held(&p), 2, "host key and strip key both held");
        assert!(peak > 1e-4, "silent: {peak}");
        {
            let mut c = p.shared.control.lock().unwrap();
            let Control { view, ui_notes, .. } = &mut *c;
            view.keys.strip_to(None);
            send(ui_notes, view);
        }
        block(&mut p);
        assert_eq!(held(&p), 1, "the strip's release leaves the host's key");
        host.push((0, [0x80, 60, 0])).unwrap();
        block(&mut p);
        assert_eq!(held(&p), 0);
    }

    /// The plugin's pads are learned notes: the host note-on a cue button learns, and every
    /// later one of that note, never plays; the control worker learns it, then taps the cue as
    /// a pad does (a launch, the same note at once a jump). Other notes play.
    #[test]
    fn learned_notes_press_cue_buttons_instead_of_playing() {
        let mut p = instrument();
        let (mut host, rx) = rtrb::RingBuffer::new(1024);
        p.midi = rx;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/cue-macros");
        let editor = kabl_ui::PatchEditor::from_log(kabl_core::load(&dir).unwrap());
        let state = editor.state().clone();
        let module = *state
            .modules
            .iter()
            .find(|(_, m)| m.kind == "cues")
            .unwrap()
            .0;
        let mut last = None;
        let mut worker = |p: &Instrument, now| {
            let mut c = p.shared.control.lock().unwrap();
            c.apply_midi(&p.shared.note_buttons, &mut last, now);
            std::mem::take(&mut c.view.launches)
        };
        {
            let mut c = p.shared.control.lock().unwrap();
            c.editor = editor;
            c.view.learn = Some((module, "btn.cue.1".into()));
        }
        assert!(worker(&p, 0.0).is_empty());
        let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
        let mut block = |p: &mut Instrument, bytes| {
            host.push((0, bytes)).unwrap();
            assert_no_alloc(|| {
                p.take_midi(256);
                p.render(&mut l, &mut r);
            });
            p.session.as_ref().unwrap().engine.keys().0
        };
        assert_eq!(
            block(&mut p, [0x99, 36, 100]),
            0,
            "the learning note is silent"
        );
        assert!(worker(&p, 1.0).is_empty(), "learning does not launch");
        {
            let c = p.shared.control.lock().unwrap();
            assert_eq!(
                kabl_ui::perform::button_mapping(c.editor.state(), module, "cue.1"),
                Some(kabl_ui::perform::Button::Note(9, 36))
            );
        }
        type Launch = fn(
            &mut Vec<kabl_engine::patch_engine::Command>,
            &kabl_core::PatchState,
            kabl_core::ModuleId,
            usize,
        ) -> Result<(), String>;
        let want = |f: Launch| {
            let mut out = Vec::new();
            f(&mut out, &state, module, 1).unwrap();
            out
        };
        assert_eq!(block(&mut p, [0x99, 36, 100]), 0);
        assert_eq!(worker(&p, 2.0), want(kabl_ui::cues::launch));
        assert_eq!(block(&mut p, [0x99, 36, 100]), 0);
        assert_eq!(worker(&p, 2.1), want(kabl_ui::cues::jump));
        assert_eq!(block(&mut p, [0x99, 37, 100]), 1, "other notes play");
        assert!(worker(&p, 3.0).is_empty());
    }

    /// `btn.cue.<N>` learns from a host note and launches past cue 8, up to 32.
    #[test]
    fn cue_buttons_learn_and_launch_up_to_cue_32() {
        let mut p = instrument();
        let (mut host, rx) = rtrb::RingBuffer::new(1024);
        p.midi = rx;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/cue-macros");
        let mut editor = kabl_ui::PatchEditor::from_log(kabl_core::load(&dir).unwrap());
        let module = *editor
            .state()
            .modules
            .iter()
            .find(|(_, m)| m.kind == "cues")
            .unwrap()
            .0;
        while kabl_ui::cues::add(&mut editor, module, &|_| 0).is_some() {}
        assert_eq!(kabl_ui::cues::cues(editor.state(), module).len(), 32);
        let state = editor.state().clone();
        p.shared.control.lock().unwrap().editor = editor;
        let mut last = None;
        let mut worker = |p: &Instrument, now| {
            let mut c = p.shared.control.lock().unwrap();
            c.apply_midi(&p.shared.note_buttons, &mut last, now);
            std::mem::take(&mut c.view.launches)
        };
        let mut block = |p: &mut Instrument, bytes| {
            host.push((0, bytes)).unwrap();
            p.take_midi(256);
        };
        for (n, note) in [(9, 60), (32, 61)] {
            p.shared.control.lock().unwrap().view.learn = Some((module, format!("btn.cue.{n}")));
            assert!(worker(&p, 0.0).is_empty());
            block(&mut p, [0x92, note, 100]);
            assert!(worker(&p, 0.0).is_empty(), "learning does not launch");
            let c = p.shared.control.lock().unwrap();
            assert_eq!(c.view.learn, None);
            assert_eq!(
                kabl_ui::perform::button_mapping(c.editor.state(), module, &format!("cue.{n}")),
                Some(kabl_ui::perform::Button::Note(2, note))
            );
        }
        let want = |n| {
            let mut out = Vec::new();
            kabl_ui::cues::launch(&mut out, &state, module, n).unwrap();
            out
        };
        block(&mut p, [0x92, 60, 100]);
        assert_eq!(worker(&p, 1.0), want(9));
        block(&mut p, [0x92, 61, 100]);
        assert_eq!(worker(&p, 2.0), want(32));
    }

    /// A note button and a CC button in one batch fire in the order they arrived.
    #[test]
    fn a_note_button_and_a_cc_button_in_one_batch_fire_in_arrival_order() {
        let p = instrument();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/cue-macros");
        let editor = kabl_ui::PatchEditor::from_log(kabl_core::load(&dir).unwrap());
        let module = *editor
            .state()
            .modules
            .iter()
            .find(|(_, m)| m.kind == "cues")
            .unwrap()
            .0;
        let (mut cc, rx) = rtrb::RingBuffer::new(16);
        let mut c = p.shared.control.lock().unwrap();
        c.cc = rx;
        c.editor = editor;
        let mut last = None;
        let buttons = &p.shared.note_buttons;
        for (action, msg) in [
            ("btn.cue.1", [0x99, 36, 100]),
            ("btn.cue.2", [0xB0, 20, 127]),
        ] {
            c.view.learn = Some((module, action.into()));
            cc.push(msg).unwrap();
            c.apply_midi(buttons, &mut last, 0.0);
        }
        // A press needs the button low first; the learning CC left it high.
        let mut run = |c: &mut Control, msgs: &[[u8; 3]], now| {
            for m in [[0xB0, 20, 0]].iter().chain(msgs) {
                cc.push(*m).unwrap();
            }
            c.view.launches.clear();
            c.apply_midi(buttons, &mut last, now);
            std::mem::take(&mut c.view.launches)
        };
        let note = run(&mut c, &[[0x99, 36, 100]], 10.0);
        let button = run(&mut c, &[[0xB0, 20, 127]], 20.0);
        assert!(!note.is_empty() && !button.is_empty() && note != button);
        let mut note_first = note.clone();
        note_first.extend(button.clone());
        let mut button_first = button;
        button_first.extend(note);
        assert_eq!(
            run(&mut c, &[[0x99, 36, 100], [0xB0, 20, 127]], 30.0),
            note_first
        );
        assert_eq!(
            run(&mut c, &[[0xB0, 20, 127], [0x99, 36, 100]], 40.0),
            button_first
        );
    }

    /// Closing the editor (or loading a sound) while the audio thread is stalled and the ring
    /// is full of the strip's note-ons: once audio runs again, every strip note ends and none
    /// of the stale ones start, without a reopened window; the host's key plays on.
    #[test]
    fn a_reset_ends_strip_notes_queued_while_audio_was_stalled() {
        let mut p = instrument();
        let (mut host, rx) = rtrb::RingBuffer::new(1024);
        p.midi = rx;
        host.push((0, [0x90, 60, 100])).unwrap();
        let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
        let mut block = |p: &mut Instrument| {
            assert_no_alloc(|| {
                p.take_midi(256);
                p.render(&mut l, &mut r);
            });
        };
        let held = |p: &Instrument| p.session.as_ref().unwrap().engine.keys().0;
        {
            let mut c = p.shared.control.lock().unwrap();
            let Control { view, ui_notes, .. } = &mut *c;
            view.keys.strip_to(Some(67));
            send(ui_notes, view);
        }
        block(&mut p);
        assert_eq!(held(&p), 2, "host key and strip key both held");
        // Audio stalls; the strip slides across keys until the ring is full.
        {
            let mut c = p.shared.control.lock().unwrap();
            let Control { view, ui_notes, .. } = &mut *c;
            for i in 0..CAPACITY {
                view.keys.strip_to(Some(40 + (i % 40) as u8));
                send(ui_notes, view);
            }
            assert_eq!(ui_notes.slots(), 0, "ring full");
            assert!(!view.keys.out.is_empty(), "offs waiting for room");
            reset(view, &p.shared.ui_notes_reset);
            assert!(view.keys.out.is_empty());
        }
        block(&mut p);
        assert_eq!(held(&p), 1, "only the host's key is left");
        assert!(p.ui_notes.is_empty(), "stale strip notes dropped");
        block(&mut p);
        assert_eq!(held(&p), 1);
    }
}
