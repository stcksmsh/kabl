//! A line of `LINE_POINTS` points as `LINE_PIECES` records of kind `Line`, and the way back.

use crate::{Kind, Record, Role};

pub const LINE_POINTS: usize = 128;
pub const LINE_PIECES: usize = LINE_POINTS / PER_PIECE;
const PER_PIECE: usize = 8;

/// Steps per unit: 16 bits hold -2 to just under 2, and 0 exactly.
const SCALE: f32 = 16384.0;
const OFFSET: f32 = 32768.0;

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
    /// Kept from -2 to 2 on the wire, to 1/32768.
    pub points: [f32; LINE_POINTS],
}

impl Line {
    /// The records of the line, in the order `LineReader` expects them.
    pub fn records(&self) -> impl Iterator<Item = Record> + '_ {
        let pieces = self.points.as_chunks::<PER_PIECE>().0.iter().enumerate();
        pieces.map(|(index, points)| {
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
                index: index as u16,
                kind: Kind::Line,
                role: Role::Line,
                voice: self.voice,
                held: self.held as u8 | (self.resting as u8) << 1,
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
                points: [0.0; LINE_POINTS],
            },
            read: 0,
        }
    }

    /// Takes the next record of the stream, of any kind. Returns the line that it completes: only
    /// one whose pieces came one after the other, each once and in order.
    pub fn read(&mut self, r: &Record) -> Option<&Line> {
        let head = |l: &Line| (l.pos, l.source, l.voice, l.held, l.resting);
        let new = (r.pos, r.source, r.voice, r.held & 1 != 0, r.held & 2 != 0);
        let next = if self.read > 0 && head(&self.line) == new {
            self.read
        } else {
            0
        };
        self.read = 0;
        if r.kind != Kind::Line || r.index as usize != next {
            return None;
        }
        (
            self.line.pos,
            self.line.source,
            self.line.voice,
            self.line.held,
            self.line.resting,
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
        let head = |l: &Line| (l.pos, l.source, l.voice, l.held, l.resting);
        head(a) == head(b)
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
        (edges.held, edges.resting) = (false, true);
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
