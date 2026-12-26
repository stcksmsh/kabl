//! Telemetry records: what the audio engine tells a visual process, as fixed 32-byte values.

mod line;

pub use line::{Line, LineReader, LINE_PIECES, LINE_POINTS, LOUDEST};

/// Size of one record on the wire (little-endian, no framing).
pub const RECORD_BYTES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// A new graph plays; forget all sources. `data` generation, `index` number of sources.
    Table,
    /// One source of the table: output port `index` of module `data`. `value` voice count.
    Source,
    /// Sample `pos` belongs to `data` (CLOCK_MONOTONIC, ns). `value` sample rate.
    Clock,
    /// Gate rose at `pos`. `index` step, `value` gate level, `aux` pitch in semitones (else 0),
    /// `held` voices high after it.
    GateOn,
    /// Gate fell at `pos`. `held` voices still high.
    GateOff,
    /// A sequencer moved; also sent once per sequencer right after each table, with where it
    /// stands. `index` step now playing, `aux` bank or pattern now playing. A drum grid's `aux`
    /// leaves out a cable on its pattern input, so with one it can differ from what plays.
    Step,
    /// `value` last value, `aux` maximum since the last scalar; both the maximum over voices.
    Scalar,
    /// `data` events dropped since the engine started.
    Drops,
    /// One of the 16 pieces of a voice's line at `pos`: eight points, packed into `data`,
    /// `value` and `aux` by `Line::records` and read by `LineReader`. Those two floats are not
    /// numbers here. Bits 0 to 3 of `index` are the number of the piece, bits 4 to 15 the pitch
    /// of the voice in 1/16 semitone from -128. `held` has bit 0 set while the gate of `voice`
    /// is high, bit 1 while the voice rests (such a line comes about 10 times a second, others
    /// every few milliseconds) and bit 2 while it sounds or rings; bits 3 and 4 count its strikes
    /// and bits 5 to 7 are its loudness: see `Line`. The pieces of a line follow each other with
    /// nothing in between.
    Line,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Table,
        Kind::Source,
        Kind::Clock,
        Kind::GateOn,
        Kind::GateOff,
        Kind::Step,
        Kind::Scalar,
        Kind::Drops,
        Kind::Line,
    ];
}

/// A hint for drawing. The identity of a source is its module and output port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Role {
    /// Records that name no source.
    None,
    Clock,
    Step,
    Env,
    Key,
    Lfo,
    Macro,
    /// A module whose voices send `Kind::Line`.
    Line,
}

impl Role {
    pub const ALL: [Role; 8] = [
        Role::None,
        Role::Clock,
        Role::Step,
        Role::Env,
        Role::Key,
        Role::Lfo,
        Role::Macro,
        Role::Line,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Record {
    /// Engine sample position. Restarts at 0 on an engine reset.
    pub pos: u64,
    pub data: u64,
    pub value: f32,
    pub aux: f32,
    /// Slot in the current table.
    pub source: u16,
    pub index: u16,
    pub kind: Kind,
    pub role: Role,
    pub voice: u8,
    pub held: u8,
}

const _: () = assert!(std::mem::size_of::<Record>() == RECORD_BYTES);

impl Record {
    pub fn to_bytes(&self) -> [u8; RECORD_BYTES] {
        let mut b = [0; RECORD_BYTES];
        b[0..8].copy_from_slice(&self.pos.to_le_bytes());
        b[8..16].copy_from_slice(&self.data.to_le_bytes());
        b[16..20].copy_from_slice(&self.value.to_le_bytes());
        b[20..24].copy_from_slice(&self.aux.to_le_bytes());
        b[24..26].copy_from_slice(&self.source.to_le_bytes());
        b[26..28].copy_from_slice(&self.index.to_le_bytes());
        b[28] = self.kind as u8;
        b[29] = self.role as u8;
        b[30] = self.voice;
        b[31] = self.held;
        b
    }

    /// `None` for an unknown kind or role.
    pub fn from_bytes(b: &[u8; RECORD_BYTES]) -> Option<Record> {
        let u64_at = |i: usize| u64::from_le_bytes(std::array::from_fn(|k| b[i + k]));
        let f32_at = |i: usize| f32::from_le_bytes(std::array::from_fn(|k| b[i + k]));
        let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        Some(Record {
            pos: u64_at(0),
            data: u64_at(8),
            value: f32_at(16),
            aux: f32_at(20),
            source: u16_at(24),
            index: u16_at(26),
            kind: *Kind::ALL.get(b[28] as usize)?,
            role: *Role::ALL.get(b[29] as usize)?,
            voice: b[30],
            held: b[31],
        })
    }
}

/// CLOCK_MONOTONIC in nanoseconds; the same clock in every process of the machine.
#[cfg(unix)]
pub fn monotonic_ns() -> u64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `t` is a valid, writable timespec.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_survive_the_wire() {
        for (k, kind) in Kind::ALL.into_iter().enumerate() {
            assert_eq!(kind as usize, k);
            for (r, role) in Role::ALL.into_iter().enumerate() {
                assert_eq!(role as usize, r);
                let rec = Record {
                    pos: u64::MAX - 1,
                    data: 7,
                    value: -0.5,
                    aux: 60.25,
                    source: 300,
                    index: 15,
                    kind,
                    role,
                    voice: 9,
                    held: 3,
                };
                assert_eq!(Record::from_bytes(&rec.to_bytes()), Some(rec));
            }
        }
        let mut bad = [0; RECORD_BYTES];
        bad[28] = 99;
        assert_eq!(Record::from_bytes(&bad), None);
    }
}
