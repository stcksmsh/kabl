# av-bus: engine telemetry bus behind the `av` feature

## Task
1. Create the crate `kabl-telemetry` with the contract, verbatim.
2. Feed it from the engine behind a new, off-by-default cargo feature `av` in `kabl-engine`: sample-accurate gates per voice, sequencer steps, scalars, a source table sized to the patch, a bounded ring with a drop counter.
3. Add an example that renders a patch offline into a record file and prints the cost of the feed.

## Branch
claude/av-bus, from origin/claude/av-main. The PR targets `claude/av-main`, never master.

## Requires
Nothing. Runs beside av-visual. Laptop. No audio device and no GPU.

## Scope
In: crates/telemetry/Cargo.toml, crates/telemetry/src/lib.rs, crates/engine/Cargo.toml, crates/engine/src/lib.rs, crates/engine/src/telemetry.rs, crates/engine/src/compile.rs, crates/engine/src/patch_engine.rs, crates/engine/tests/telemetry.rs, crates/engine/examples/telemetry_dump.rs, Cargo.lock
Out: crates/ui, crates/visual, crates/engine/src/facetap.rs, tests/golden_renders.txt, THIRD-PARTY-NOTICES.md, CI files, audio ring (R3), cue-landed events (R5)

## Facts
- Root `Cargo.toml` has members `crates/*`, so a new crate needs no root edit.
- Pattern to copy: `crates/engine/src/facetap.rs`. Its per-instance slot table is a `Box<[u8]>` (:116) allocated in `FaceTaps::new(instances)` (:131). It cannot be reused: `MAX_FACE_TAPS = 16` (:17), and it reports windows, not edges.
- `CompiledPatch` holds `module_origin: Vec<(ModuleId, Option<usize>)>` (compile.rs:553; the option is the voice) and `module_channel` (:555; above 0 is the second stereo channel, skip it). `FaceTaps::new` is called at :2134.
- Read outputs beside `self.faces.feed` (compile.rs:2717), directly after the instance's process step. Later steps reuse the buffers (`coalesce_buffers`).
- `CompiledPatch::seqs` (compile.rs:2400) shows how to get step and bank from `Seq` and `DrumGrid`.
- `PatchEngine` struct literals: patch_engine.rs:271 and :308. `reset` (:225) sets `rendered = 0`. `process_block` is at :1020 and `self.rendered += BLOCK` at :1100. The faces block-end below it picks `incoming`, else `active`; do the same.
- Sources by role:
  - Clock: `clock` output 0.
  - Step: `seq` output 0, with pitch on output 1; each `drum.grid` row output is one source with `Source.index` = row.
  - Key: `midi.in` output 0, with pitch on output 1.
  - Env: `env.adsr` output 0.
  - Lfo: `lfo` first output.
  - Macro: each `macro` output, with `Source.index` = output.
- A `drum.grid` gate level is `0.5 + 0.5 * velocity`, so it is always above 0.5.
- Test helpers to copy: the allocator set-up and `keys()` in `crates/engine/tests/facetap.rs`, its test at :159, and the sequencer patches in `tests/launch.rs`.
- `examples/bench_patches.rs` drives `CompiledPatch` directly, so it never exercises an attached ring.

## The contract

- Home: `crates/telemetry/src/lib.rs`, crate `kabl-telemetry`, depending on `libc` only. **Owned by av-bus.**
- av-visual starts with a byte-identical copy at `crates/visual/src/record.rs`; av-live deletes the copy.
- Neither builder changes the contract alone. A needed change is BLOCKED to the coordinator.

```rust
//! Telemetry records: what the audio engine tells a visual process, as fixed 32-byte values.

/// Size of one record on the wire (little-endian, no framing).
pub const RECORD_BYTES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// A new graph plays; forget all sources. `data` generation, `index` number of sources.
    Table,
    /// One source of the table. `data` module id, `index` lane (drum row, macro output),
    /// `value` voice count.
    Source,
    /// Sample `pos` belongs to `data` (CLOCK_MONOTONIC, ns). `value` sample rate.
    Clock,
    /// Gate rose at `pos`. `index` step, `value` gate level, `aux` pitch in semitones (else 0),
    /// `held` voices high after it.
    GateOn,
    /// Gate fell at `pos`. `held` voices still high.
    GateOff,
    /// A sequencer moved. `index` step now playing, `aux` bank or pattern now playing.
    Step,
    /// `value` last value, `aux` maximum since the last scalar; both the maximum over voices.
    Scalar,
    /// `data` events dropped since the engine started.
    Drops,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Table,
        Kind::Source,
        Kind::Clock,
        Kind::GateOn,
        Kind::GateOff,
        Kind::Step,
        Kind::Scalar,
        Kind::Drops,
    ];
}

/// What a source is in the music.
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
}

impl Role {
    pub const ALL: [Role; 7] = [
        Role::None,
        Role::Clock,
        Role::Step,
        Role::Env,
        Role::Key,
        Role::Lfo,
        Role::Macro,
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
```

**Polyphony (R4)**
- Any-voice gate: `held` going 0 to 1, or back to 0.
- Newest note: the last `GateOn`.
- Per-voice lanes: `voice`.
- Level: the maximum over voices.

**Engine API, compiled only with the cargo feature `av`:**

```rust
impl PatchEngine {
    pub fn telemetry(&mut self, tx: Option<rtrb::Producer<Record>>);
    pub fn telemetry_clock(&mut self, mono_ns: u64);
    pub fn telemetry_dropped(&self) -> u64;
}
```

## Constraints
- Without `av`, no telemetry code or field is compiled. `kabl-telemetry` is an optional dependency.
- With `av` and no ring attached, the feed is one branch per instance.
- Audio thread: no allocation, lock or system call. The time comes in through `telemetry_clock`.
- Collect events of a block in a per-graph buffer allocated at compile time and sized from the patch. Drain it into the ring at block end, from the playing graph only. `pos` is block start plus the offset in the block.
- Gate threshold is 0.5. Event order in the ring is by `pos` within a source.
- Announce Table plus all Source records as one group, only when the ring has room for the whole group; otherwise retry next block and count that block's events as dropped.
- Ring full: drop the newest event and count it. Send `Drops` when the count changed and there is room.
- Scalars every 4 blocks, only while the ring is less than half full. A skipped scalar is not a drop.
- `Step` records come at block accuracy, when step or bank changed; for `drum.grid`, only from its row-0 source.
- Least code that works; no abstraction beyond the proof. Do not change the contract; if it cannot work, report BLOCKED.
- Cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4`. Never set CARGO_TARGET_DIR, never `cargo clean`. Run tests per target. Send long output to a file.
- The shared target dir can hand you another checkout's compiled code (cargo decides by file time). Right before each local test, clippy or binary run you report, run `git ls-files -z '*.rs' | xargs -0 touch` in your worktree. CI builds from scratch and is the proof; say which items only a local run covers.
- `git commit -s` with a blank line before Signed-off-by. No Claude attribution, no session link. PR body through `gh api`. Never `git add -A`.
- Write nothing under /home or /tmp. Scratch is /secondary/Programming/Github/kabl-av/.claude/tmp/av-bus/, deleted at the end.

## Edges
- Graph swap: the new graph announces a new table. Its edge state starts from the first sample it sees, so a gate already high is not a new GateOn; count it in `held`.
- Crossfade: only the incoming graph reports, so no event appears twice.
- Engine reset: `pos` restarts at 0. Clear edge state.
- Two edges of one gate in one block both appear.
- A producer whose consumer is gone fills up and then drops; it never fails.
- A patch with no sources sends a Table with count 0.
- More than 16 sources, and 8 voices starting on the same sample, both fit.

## Deliverables
- The crate, the feature, `tests/telemetry.rs`, and `telemetry_dump PATCH_DIR OUT_FILE SECONDS`.
- `telemetry_dump` attaches a ring, drains it after each block, calls `telemetry_clock` once per 256 samples with synthetic time derived from `pos`, writes raw records, and prints records per kind, drops, and median and p99.9 block time with and without the ring.
- The PR states those numbers for patches/composition and patches/grid-cues.

## Done means
1. Gates land on the exact sample, for a sequencer and for a played chord: `cargo test -p kabl-engine --features av --test telemetry edges_are_sample_accurate`.
2. Per-voice events carry voice, pitch and `held`, and the level is the maximum over voices: test `chords_keep_their_voices`.
3. A patch with more than 16 sources announces and reports every one: test `the_table_fits_the_patch`.
4. A too-small ring drops, counts exactly and recovers; a large enough ring drops nothing: test `overflow_is_counted`.
5. Nothing allocates on the audio path across note events, overflow and a graph swap: test `nothing_allocates`, under assert_no_alloc.
6. Output is bit-identical with the ring attached, detached and absent: test `the_sound_is_the_same`, and `cargo test -p kabl-engine --test golden_renders` with and without `--features av`.
7. On patches/composition the attached ring adds at most 27 us to the median block (2 % of the 1333 us budget): `telemetry_dump` in release.
8. Clippy with `-D warnings` is clean for `kabl-telemetry` and `kabl-engine`, all targets, with and without `--features av`.
