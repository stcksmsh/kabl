//! Where records come from: stdin, a recorded file or a synthetic player. All of them end up as
//! bytes in the same reader thread.

use std::io::{self, Read};
use std::sync::mpsc::{sync_channel, Receiver};
use std::time::{Duration, Instant};

use crate::monotonic_ns;
use kabl_telemetry::{Kind, Record, Role, RECORD_BYTES};

pub type Bytes = [u8; RECORD_BYTES];

/// Reads whole records on a thread until the input ends, which closes the channel, or fails,
/// which sends the error first. The bound keeps a flooding writer from filling the memory.
pub fn spawn(mut input: impl Read + Send + 'static) -> Receiver<io::Result<Bytes>> {
    let (tx, rx) = sync_channel(1 << 16);
    std::thread::spawn(move || {
        while let Some(record) = next_record(&mut input).transpose() {
            let failed = record.is_err();
            if tx.send(record).is_err() || failed {
                break;
            }
        }
    });
    rx
}

/// `None` at the end of the input; a partial last record is dropped.
pub fn next_record(input: &mut impl Read) -> io::Result<Option<Bytes>> {
    let mut b = [0; RECORD_BYTES];
    match input.read_exact(&mut b) {
        Ok(()) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
        Err(e) => Err(e),
    }
}

/// Plays records in real time by their `pos` and stamps each Clock with the current time.
pub struct Paced<I> {
    records: I,
    /// The position and time that pacing counts from.
    start: Option<(u64, Instant)>,
    rate: f32,
}

impl<I: Iterator<Item = io::Result<Bytes>>> Paced<I> {
    pub fn new(records: I) -> Self {
        Paced {
            records,
            start: None,
            rate: 48000.0,
        }
    }
}

impl<I: Iterator<Item = io::Result<Bytes>>> Read for Paced<I> {
    /// `buf` is always one whole record: `next_record` is the only reader.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(mut bytes) = self.records.next().transpose()? else {
            return Ok(0);
        };
        if let Some(mut rec) = Record::from_bytes(&bytes) {
            let new_rate = rec.kind == Kind::Clock && rec.value >= 1.0 && rec.value != self.rate;
            if new_rate {
                self.rate = rec.value;
            }
            let (pos, at) = match self.start {
                Some(start) if !new_rate && rec.pos >= start.0 => start,
                _ => *self.start.insert((rec.pos, Instant::now())),
            };
            let ahead = (rec.pos - pos) as f64 / self.rate as f64 - at.elapsed().as_secs_f64();
            if ahead > 0.0 {
                std::thread::sleep(Duration::from_secs_f64(ahead.min(1e9)));
            }
            if rec.kind == Kind::Clock {
                rec.data = monotonic_ns();
                bytes = rec.to_bytes();
            }
        }
        buf.copy_from_slice(&bytes);
        Ok(RECORD_BYTES)
    }
}

/// Samples between two synthetic Clock records; 12 of them make a sixteenth at 120 BPM.
const TICK: u64 = 500;
const TICKS_PER_STEP: u64 = 12;
const STEPS_PER_BANK: u64 = 16 * 8;

/// Two sequencer rows, then four drum rows. One bit per step, step 0 first from the right.
const BANKS: [[u16; 6]; 2] = [
    [0x4949, 0x1121, 0x1111, 0x1010, 0x5555, 0x8420],
    [0x5B25, 0x0841, 0x0909, 0x9010, 0xFFFF, 0x2482],
];
const PITCH: [f32; 8] = [0.0, 3.0, 7.0, 10.0, 12.0, 7.0, 5.0, 3.0];
const CHORD: [f32; 4] = [0.0, 3.0, 7.0, 10.0];
const DRUM: u16 = 2;
const CLOCK: u16 = 6;
const CHORD_KEYS: u16 = 7;
const ENV: u16 = 8;
const LFO: u16 = 9;
const SOURCES: u16 = 10;

/// An endless patch: two sequencers, a drum grid, a chord, an envelope and an LFO. The bank
/// changes every 8 bars.
pub fn synthetic() -> impl Iterator<Item = Bytes> {
    (0..).flat_map(tick).map(|r| r.to_bytes())
}

fn tick(n: u64) -> Vec<Record> {
    let rec = |kind, role, source, index, value| Record {
        pos: n * TICK,
        data: 0,
        value,
        aux: 0.0,
        source,
        index,
        kind,
        role,
        voice: 0,
        held: 0,
    };
    let mut out = Vec::new();
    if n == 0 {
        out.push(rec(Kind::Table, Role::None, 0, SOURCES, 0.0));
        for s in 0..SOURCES {
            let (role, module, port, voices) = match s {
                CLOCK => (Role::Clock, 3, 0, 1.0),
                CHORD_KEYS => (Role::Key, 4, 0, 4.0),
                ENV => (Role::Env, 5, 0, 1.0),
                LFO => (Role::Lfo, 6, 0, 1.0),
                s if s >= DRUM => (Role::Step, 2, s - DRUM, 1.0),
                s => (Role::Step, s as u64, 0, 1.0),
            };
            out.push(Record {
                data: module,
                ..rec(Kind::Source, role, s, port, voices)
            });
        }
    }
    out.push(rec(Kind::Clock, Role::None, 0, 0, 48000.0));

    let (step, phase) = (n / TICKS_PER_STEP, n % TICKS_PER_STEP);
    let (bank, cell) = (step / STEPS_PER_BANK, step % 16);
    // Gates last half a step.
    let gate = match phase {
        0 => Some((Kind::GateOn, 1)),
        6 => Some((Kind::GateOff, 0)),
        _ => None,
    };
    if let Some((kind, held)) = gate {
        if step % 4 == 0 {
            out.push(Record {
                held,
                ..rec(kind, Role::Clock, CLOCK, 0, 1.0)
            });
        }
        for (row, bits) in (0..).zip(BANKS[bank as usize % BANKS.len()]) {
            if kind == Kind::GateOn {
                out.push(Record {
                    aux: bank as f32,
                    ..rec(Kind::Step, Role::Step, row, cell as u16, 0.0)
                });
            }
            if bits >> cell & 1 == 1 {
                let pitch = PITCH[(step + row as u64 * 3) as usize % PITCH.len()];
                out.push(Record {
                    held,
                    aux: if row < DRUM { pitch } else { 0.0 },
                    ..rec(kind, Role::Step, row, cell as u16, 1.0)
                });
            }
        }
    }
    let chord = match (cell, phase) {
        (0, 0) => Some(Kind::GateOn),
        (12, 0) => Some(Kind::GateOff),
        _ => None,
    };
    if let Some(kind) = chord {
        let root = [0.0, -4.0, 3.0, -2.0][(step / 16 % 4) as usize];
        for (voice, note) in (0..).zip(CHORD) {
            out.push(Record {
                aux: root + note,
                voice,
                held: if kind == Kind::GateOn {
                    voice + 1
                } else {
                    3 - voice
                },
                ..rec(kind, Role::Key, CHORD_KEYS, 0, 1.0)
            });
        }
    }

    let bar = (n % (16 * TICKS_PER_STEP)) as f32 / (16 * TICKS_PER_STEP) as f32;
    let env = (-3.0 * bar).exp();
    let lfo = (n as f32 * 0.004).sin();
    for (role, source, value) in [(Role::Env, ENV, env), (Role::Lfo, LFO, lfo)] {
        out.push(Record {
            aux: value,
            ..rec(Kind::Scalar, role, source, 0, value)
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paced_plays_in_real_time() {
        let rec = |kind, pos| Record {
            pos,
            data: 7,
            value: 1000.0,
            aux: 0.0,
            source: 0,
            index: 0,
            kind,
            role: Role::None,
            voice: 0,
            held: 0,
        };
        // 1000 samples a second. The input starts late, and its engine starts again once.
        let records = [
            (rec(Kind::Clock, 5000), 0),
            (rec(Kind::GateOn, 5100), 100),
            (rec(Kind::Clock, 5150), 150),
            (rec(Kind::GateOn, 20), 150),
            (rec(Kind::Clock, 120), 250),
        ];
        let mut unknown = records[0].0.to_bytes();
        unknown[28] = 99;
        let bytes = records.map(|(r, _)| Ok(r.to_bytes()));
        let mut paced = Paced::new(bytes.into_iter().chain([Ok(unknown)]));

        let start = Instant::now();
        for (sent, due) in records {
            let before = monotonic_ns();
            let bytes = next_record(&mut paced).unwrap().unwrap();
            let after = monotonic_ns();
            // Never early. Late is up to the machine, so that bound is wide.
            let at = start.elapsed();
            assert!(at >= Duration::from_millis(due), "{sent:?} after {at:?}");
            assert!(at < Duration::from_secs(4), "{sent:?} after {at:?}");
            let got = Record::from_bytes(&bytes).unwrap();
            if sent.kind == Kind::Clock {
                assert!((before..=after).contains(&got.data), "{got:?}");
            }
            assert_eq!(Record { data: 7, ..got }, sent);
            assert!(sent.kind == Kind::Clock || got.data == 7);
        }
        assert_eq!(next_record(&mut paced).unwrap(), Some(unknown));
        assert_eq!(next_record(&mut paced).unwrap(), None);
    }
}
