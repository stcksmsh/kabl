# av-visual: the `kabl-visual` window with two looks

## Task
1. Build the binary `kabl-visual`: reads telemetry records from stdin, a file or a built-in synthetic player, and keeps a small scene state from them.
2. Draw two looks as WGSL through wgpu on Vulkan, windowed, fullscreen on a chosen display, or headless.
3. Measure event-to-present latency and frame pacing, and print them.

## Branch
claude/av-visual, from origin/claude/av-main. The PR targets `claude/av-main`, never master.

## Requires
Nothing. Runs beside av-bus. **Suits the cloud container**: llvmpipe and xvfb are enough (`mesa-vulkan-drivers`, `xvfb`). It needs no audio.

## Scope
In: crates/visual/Cargo.toml, crates/visual/src/main.rs, crates/visual/src/record.rs, crates/visual/src/source.rs, crates/visual/src/scene.rs, crates/visual/src/gpu.rs, crates/visual/src/lattice.wgsl, crates/visual/src/rings.wgsl, THIRD-PARTY-NOTICES.md, Cargo.lock, .github/workflows/ci.yml
Out: crates/telemetry, crates/engine, crates/ui, tools, every other CI file, spectrum or waveform drawing, text, presets, bindings

## Facts
- `record.rs` is the contract, verbatim, including its test. The crate that will own it lands in av-bus; av-live removes this copy. Needs `libc = "0.2"`.
- Dependencies: `wgpu = { version = "29", default-features = false, features = ["std", "wgsl", "vulkan"] }`, `winit = { version = "0.30", default-features = false, features = ["rwh_06", "x11", "wayland", "wayland-dlopen"] }`. The lock must stay at wgpu 29.0.4 and winit 0.30.13.
- About eight Vulkan packages (ash, gpu-allocator, gpu-descriptor and theirs) enter the lock. That is expected and approved by the plan. Nothing else new: no pollster, bytemuck, clap or rand.
- `block_on` is a few lines with `std::task::Waker::noop()`.
- wgpu re-exports naga, so a unit test can parse and validate WGSL with no GPU.
- Adapter choice needs no code: `VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json` selects llvmpipe, `intel_icd.json` the Iris Xe.
- The look to follow is `tools/examples/av_proof.rs`: palettes `SCENES` :535, motion `step` :803-1112, bloom/tonemap/vignette/grain `compose` :1113. The spectrum ring and core waveform there need audio samples: leave them out.
- **Lattice**: one row of 16 cells per Step source, near the bottom (rows end at y = 0.855 h, x 0.12-0.88 w). A hit heats its cell, which decays as exp(-dt/4). A playhead shows the current step, a beam runs from the hit to the core, and a gold arc joins rows that hit together.
- **Rings**: each GateOn sends a ring from the core over a feedback buffer. Warp per frame: zoom 1.0035 + 0.006 energy + 0.012 punch; punch decays as exp(-9 dt) from each clock tick, flash as exp(-2.5 dt). A bank change moves to the next palette and sends three shockwaves.
- Event time is `clock.data + (pos - clock.pos) / rate`, from the latest Clock record.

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
- Flags: `--look lattice|rings`, `--synthetic`, `--replay FILE`, `--list-displays`, `--display N`, `--fullscreen`, `--headless`, `--secs N`, `--metrics FILE`, `--crash-after SECS` (panics on purpose, for the kill test). Default source: stdin.
- The synthetic player and the replay send bytes through the same decoder as stdin, paced in real time, with Clock records re-stamped to now. The synthetic player has two sequencer rows, a drum grid, a chord, an envelope, an LFO and a bank change every 8 bars.
- One reader thread and one std channel. Rendering never blocks on input.
- Present with Fifo and frame latency 1. Fullscreen is borderless on the chosen monitor. Headless draws 1920x1200 offscreen at 60 Hz.
- Latency endpoint: the GPU has finished the first frame drawn with the event. Name it "event to GPU done" everywhere, never "event to photon".
- Metrics, printed on exit and rewritten to `--metrics` each second: events, drops reported, latency p50/p99/max, frame interval p50/p99/max, missed frames (> 1.5x refresh period), adapter name.
- Least code that works; no abstraction beyond the proof. No lint suppressions. Do not change the contract; report BLOCKED instead.
- On the laptop, cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4`; in the cloud container plain `cargo +1.100.0`. Never set CARGO_TARGET_DIR, never `cargo clean`. Send long output to a file.
- The shared target dir can hand you another checkout's compiled code (cargo decides by file time). Right before each local test, clippy or binary run you report, run `git ls-files -z '*.rs' | xargs -0 touch` in your worktree. CI builds from scratch and is the proof; say which items only a local run covers.
- `git commit -s` with a blank line before Signed-off-by. No Claude attribution, no session link. PR body through `gh api`. Never `git add -A`.
- Write nothing under /home or /tmp. Scratch is `.claude/tmp/av-visual/` in the kabl checkout (/secondary/Programming/Github/kabl/ on the laptop), deleted at the end.

## Edges
- stdin closes: exit 0. A partial last record is ignored. An unknown record is skipped and counted.
- No Clock yet, or `pos` jumps backwards (engine reset): draw, but take no latency sample until the next Clock.
- A new Table replaces all sources; the feedback image stays.
- Events for a source not in the table are ignored.
- No records for a while: the picture calms down and frames keep coming.
- Window resize, lost or outdated surface: reconfigure, do not exit.
- `--display N` out of range: print the list and exit 2. No Vulkan adapter: one clear line and exit 1.

## Deliverables
- The binary with both looks.
- One headless PNG or clip per look from the synthetic source, for the coordinator to show the owner.
- The PR gives metrics from llvmpipe, labelled as such, and the list of packages added to the lock.

## Done means
1. Both shaders validate without a GPU: `cargo test -p kabl-visual shaders_validate`.
2. Records drive the scene: heat, playhead, `held`, bank change, table replacement, `pos` reset and unknown bytes: `cargo test -p kabl-visual scene_follows_records`.
3. Both looks draw a non-black frame that changes when an event arrives, on llvmpipe: test `looks_react`, not ignored, run by the CI `test` job, which installs `mesa-vulkan-drivers`.
4. `kabl-visual --synthetic --headless --secs 30 --metrics FILE` exits 0 with every metric present and more than 0 latency samples, for each look.
5. `kabl-visual --synthetic --secs 10` opens a window and exits 0 under `xvfb-run`, and `--list-displays` lists at least one display.
6. Closing stdin ends the process with exit 0: `cargo test -p kabl-visual ends_with_its_input`.
7. The lock has one version each of wgpu, winit and naga, unchanged from the base: `git diff origin/claude/av-main -- Cargo.lock` changes no existing version line.
8. `cargo clippy -p kabl-visual --all-targets -- -D warnings` is clean.
9. The notices match the lock: `python3 -I packaging/gen-notices.py` prints exactly THIRD-PARTY-NOTICES.md, and `cargo deny check licenses` passes (locally or in the CI licenses job).
