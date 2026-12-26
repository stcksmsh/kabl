//! A line of `LINE_POINTS` points as `LINE_PIECES` records of kind `Line`, and the way back.

use crate::{Kind, Record, Role};

pub const LINE_POINTS: usize = 128;
pub const LINE_PIECES: usize = LINE_POINTS / PER_PIECE;
const PER_PIECE: usize = 8;

/// Steps per unit: 16 bits hold -2 to just under 2, and 0 exactly.
const SCALE: f32 = 16384.0;
const OFFSET: f32 = 32768.0;

/// `index` holds the piece number in these low bits and the pitch above them.
const PIECE_BITS: u32 = 4;
/// Steps per semitone and the step of pitch 0: 12 bits hold -128 to just under 128.
const PITCH_SCALE: f32 = 16.0;
const PITCH_ZERO: f32 = 2048.0;
const PITCH_MAX: u16 = 4095;
/// `held` holds three flags, then the strikes, then the loudness.
const STRIKES_AT: u32 = 3;
const LOUDNESS_AT: u32 = 5;
const STRIKES_MASK: u8 = 3;

const _: () = assert!(LINE_PIECES == 1 << PIECE_BITS);

/// The highest `Line::loudness`.
pub const LOUDEST: u8 = 7;

/// One voice's line at sample `pos`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub pos: u64,
    /// Slot in the current table.
    pub source: u16,
    pub voice: u8,
    /// The gate of the voice is high.
    pub held: bool,
    /// The voice has gone quiet, and its lines come about 10 times a second.
    pub resting: bool,
    /// The voice has had its gate high or its wired envelopes up since it last rested, so it
    /// still rings. A silent voice whose line is sent all the same, as after a new table, has not.
    pub sounding: bool,
    /// Goes up by one, 3 to 0, when the voice was struck since its line before, however short the
    /// note was. Strikes between two lines count as one.
    pub strikes: u8,
    /// Of the voice's wired envelopes, from 1 just above silence to `LOUDEST` in equal steps of
    /// decibels; 0 is silent. A voice without one is at `LOUDEST` while it sounds.
    pub loudness: u8,
    /// What the voice plays, in semitones from C4: kept from -128 to 128 on the wire, to 1/32.
    /// What is no number is 0.
    pub pitch: f32,
    /// Kept from -2 to 2 on the wire, to 1/32768.
    pub points: [f32; LINE_POINTS],
}

impl Line {
    /// The records of the line, in the order `LineReader` expects them.
    pub fn records(&self) -> impl Iterator<Item = Record> + '_ {
        let pitch = if self.pitch.is_nan() { 0.0 } else { self.pitch };
        // The cast stops at 0.
        let pitch = (pitch * PITCH_SCALE + PITCH_ZERO + 0.5) as u16;
        let pitch = pitch.min(PITCH_MAX) << PIECE_BITS;
        let held = self.held as u8
            | (self.resting as u8) << 1
            | (self.sounding as u8) << 2
            | (self.strikes & STRIKES_MASK) << STRIKES_AT
            | self.loudness.min(LOUDEST) << LOUDNESS_AT;
        let pieces = self.points.as_chunks::<PER_PIECE>().0.iter().enumerate();
        pieces.map(move |(index, points)| {
            let mut b = [0; 2 * PER_PIECE];
            for (b, y) in b.as_chunks_mut().0.iter_mut().zip(points) {
                // The cast stops at both ends.
                let step = (y * SCALE + OFFSET + 0.5) as u16;
                *b = step.to_le_bytes();
            }
            let u32_at = |i: usize| u32::from_le_bytes(std::array::from_fn(|k| b[i + k]));
            Record {
                pos: self.pos,
                data: u32_at(0) as u64 | (u32_at(4) as u64) << 32,
                value: f32::from_bits(u32_at(8)),
                aux: f32::from_bits(u32_at(12)),
                source: self.source,
                index: index as u16 | pitch,
                kind: Kind::Line,
                role: Role::Line,
                voice: self.voice,
                held,
            }
        })
    }
}

/// Puts lines together from a stream of records.
#[derive(Clone, Debug)]
pub struct LineReader {
    line: Line,
    /// Pieces of `line` read.
    read: usize,
}

impl LineReader {
    pub fn new() -> Self {
        LineReader {
            line: Line {
                pos: 0,
                source: 0,
                voice: 0,
                held: false,
                resting: false,
                sounding: false,
                strikes: 0,
                loudness: 0,
                pitch: 0.0,
                points: [0.0; LINE_POINTS],
            },
            read: 0,
        }
    }

    /// Takes the next record of the stream, of any kind. Returns the line that it completes: only
    /// one whose pieces came one after the other, each once and in order.
    pub fn read(&mut self, r: &Record) -> Option<&Line> {
        let head = |l: &Line| {
            let state = (l.held, l.resting, l.sounding, l.strikes, l.loudness);
            (l.pos, l.source, l.voice, state, l.pitch)
        };
        let strikes = r.held >> STRIKES_AT & STRIKES_MASK;
        let flag = |bit: u8| r.held & bit != 0;
        let state = (flag(1), flag(2), flag(4), strikes, r.held >> LOUDNESS_AT);
        let pitch = ((r.index >> PIECE_BITS) as f32 - PITCH_ZERO) / PITCH_SCALE;
        let new = (r.pos, r.source, r.voice, state, pitch);
        let next = if self.read > 0 && head(&self.line) == new {
            self.read
        } else {
            0
        };
        self.read = 0;
        if r.kind != Kind::Line || r.index as usize % LINE_PIECES != next {
            return None;
        }
        (
            self.line.pos,
            self.line.source,
            self.line.voice,
            (
                self.line.held,
                self.line.resting,
                self.line.sounding,
                self.line.strikes,
                self.line.loudness,
            ),
            self.line.pitch,
        ) = new;
        let mut b = [0; 2 * PER_PIECE];
        b[..8].copy_from_slice(&r.data.to_le_bytes());
        b[8..12].copy_from_slice(&r.value.to_bits().to_le_bytes());
        b[12..].copy_from_slice(&r.aux.to_bits().to_le_bytes());
        let points = &mut self.line.points[next * PER_PIECE..];
        for (y, b) in points.iter_mut().zip(b.as_chunks().0) {
            *y = (u16::from_le_bytes(*b) as f32 - OFFSET) / SCALE;
        }
        if next + 1 < LINE_PIECES {
            self.read = next + 1;
            return None;
        }
        Some(&self.line)
    }
}

impl Default for LineReader {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RECORD_BYTES;

    fn line(pos: u64, voice: u8) -> Line {
        Line {
            pos,
            source: 3,
            voice,
            held: true,
            resting: false,
            sounding: true,
            strikes: voice % 4,
            loudness: 7 - voice % 8,
            pitch: voice as f32 - 7.0625,
            points: std::array::from_fn(|i| (i as f32 * 0.37 + pos as f32 + voice as f32).sin()),
        }
    }

    /// What the reader makes of `records` after they went over the wire.
    fn lines(records: &[Record]) -> Vec<Line> {
        let mut reader = LineReader::new();
        let wire = records.iter().map(Record::to_bytes);
        wire.filter_map(|b: [u8; RECORD_BYTES]| {
            let r = Record::from_bytes(&b).expect("a known kind");
            reader.read(&r).copied()
        })
        .collect()
    }

    fn same(a: &Line, b: &Line) -> bool {
        let state = |l: &Line| (l.held, l.resting, l.sounding, l.strikes, l.loudness);
        let head = |l: &Line| (l.pos, l.source, l.voice, l.pitch);
        head(a) == head(b)
            && state(a) == state(b)
            && a.points
                .iter()
                .zip(b.points)
                .all(|(a, b)| (a - b).abs() < 1e-4)
    }

    fn records(l: &Line) -> Vec<Record> {
        l.records().collect()
    }

    #[test]
    fn a_line_survives_the_wire() {
        let mut edges = line(u64::MAX, 255);
        (edges.held, edges.resting, edges.sounding) = (false, true, false);
        edges.pitch = -128.0;
        edges.points[..8].copy_from_slice(&[0.0, -2.0, 2.0, 1.0, -1.0, -1e-4, 1.99, -0.007]);
        for l in [line(5, 0), edges] {
            let r = records(&l);
            assert_eq!(r.len(), LINE_PIECES);
            assert!(r.iter().all(|r| r.kind == Kind::Line && r.pos == l.pos));
            let got = lines(&r);
            assert!(got.len() == 1 && same(&got[0], &l), "{got:?}");
        }
        assert_eq!(lines(&records(&edges))[0].points[0], 0.0);
        // Out of range stops at the ends, and what is no number does not come back as one.
        let mut far = line(5, 0);
        far.points[..3].copy_from_slice(&[9.0, -9.0, f32::NAN]);
        let got = lines(&records(&far))[0].points;
        assert!(got[0] > 1.9999 && got[1] == -2.0 && got[2].abs() <= 2.0);
    }

    #[test]
    fn pitch_and_state_survive_the_wire() {
        let at = |pitch| Line {
            pitch,
            ..line(5, 1)
        };
        let back = |pitch| {
            let got = lines(&records(&at(pitch)));
            assert_eq!(got.len(), 1, "{pitch}");
            assert!(same(&at(got[0].pitch), &got[0]), "{pitch} changed the rest");
            got[0].pitch
        };
        for step in -2048..2048 {
            let pitch = step as f32 / 16.0;
            assert_eq!(back(pitch), pitch);
            assert!((back(pitch + 0.03) - pitch - 0.03).abs() <= 1.0 / 16.0);
        }
        for (pitch, kept) in [
            (128.0, 127.9375),
            (1e9, 127.9375),
            (f32::INFINITY, 127.9375),
            (-128.1, -128.0),
            (f32::NEG_INFINITY, -128.0),
            (f32::NAN, 0.0),
        ] {
            assert_eq!(back(pitch), kept, "{pitch}");
        }
        // Each bit of `held` alone and with the others.
        for bits in 0..=255 {
            let sent = Line {
                held: bits & 1 != 0,
                resting: bits & 2 != 0,
                sounding: bits & 4 != 0,
                strikes: bits >> 3 & 3,
                loudness: bits >> 5,
                ..line(5, 1)
            };
            let r = records(&sent);
            assert!(r.iter().all(|r| r.held == bits));
            assert!(same(&lines(&r)[0], &sent), "{bits}");
        }
        // Too large a number does not spill into its neighbour.
        let far = Line {
            strikes: 6,
            loudness: 255,
            ..line(5, 1)
        };
        let got = lines(&records(&far))[0];
        assert_eq!((got.strikes, got.loudness), (2, LOUDEST));
        assert_eq!((got.held, got.resting, got.sounding), (true, false, true));
    }

    #[test]
    fn pieces_of_two_pitches_or_states_make_no_line() {
        let one = line(100, 0);
        let others = [
            Line {
                pitch: one.pitch + 0.0625,
                ..one
            },
            Line {
                sounding: false,
                ..one
            },
            Line { strikes: 3, ..one },
            Line { loudness: 1, ..one },
        ];
        let a = records(&one);
        for other in others {
            let b = records(&other);
            for at in 1..LINE_PIECES {
                assert!(lines(&[&a[..at], &b[at..]].concat()).is_empty(), "{at}");
            }
            assert_eq!(lines(&[&a[..5], &b].concat()).len(), 1);
        }
    }

    #[test]
    fn a_broken_stream_gives_no_mixed_line() {
        let sent = [line(100, 0), line(100, 1), line(356, 0), line(356, 1)];
        let whole: Vec<Record> = sent.iter().flat_map(Line::records).collect();
        let check = |what: &str, stream: &[Record], good: usize| {
            let got = lines(stream);
            let real = got.iter().all(|g| sent.iter().any(|s| same(g, s)));
            assert!(real, "{what}: a line nobody sent");
            assert_eq!(got.len(), good, "{what}");
        };
        check("whole", &whole, 4);
        let line_of = |at: usize| at / LINE_PIECES;
        for at in 0..whole.len() {
            let mut lost = whole.clone();
            lost.remove(at);
            check(&format!("without {at}"), &lost, 3);
            let mut double = whole.clone();
            double.insert(at, whole[at]);
            // A second last piece comes after its line is complete.
            let last = at % LINE_PIECES == LINE_PIECES - 1;
            check(&format!("{at} doubled"), &double, 3 + last as usize);
            for other in at + 1..whole.len() {
                let mut swapped = whole.clone();
                swapped.swap(at, other);
                let hurt = 1 + (line_of(at) != line_of(other)) as usize;
                check(&format!("{at} and {other} swapped"), &swapped, 4 - hurt);
            }
        }
        // Two voices piece by piece, and one voice's first half before another's second.
        let [a, b] = [&whole[..16], &whole[16..32]];
        let zipped: Vec<Record> = a.iter().zip(b).flat_map(|(a, b)| [*a, *b]).collect();
        check("mixed", &zipped, 0);
        check("halves", &[&a[..8], &b[8..]].concat(), 0);
        // The same voice at two times.
        check("times", &[&whole[..8], &whole[40..48]].concat(), 0);
    }

    #[test]
    fn a_new_table_forgets_a_half_read_line() {
        let r = records(&line(0, 0));
        let table = Record {
            kind: Kind::Table,
            role: Role::None,
            ..r[0]
        };
        assert!(lines(&[&r[..8], &[table], &r[8..]].concat()).is_empty());
        assert_eq!(lines(&[&r[..8], &[table], &r].concat()).len(), 1);
    }
}
