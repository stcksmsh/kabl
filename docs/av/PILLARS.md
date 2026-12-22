# kabl V2: two planes and pillars, architecture study

Read-only; nothing was built or run. Paths are relative to the V2 checkout. `[bus]` = .claude/worktrees/av-bus, `[vis]` = .claude/worktrees/av-visual (read at 4badd872; the PR head is now 59296275, which I did not read).

## Short answer
- **Default pillar: the audio thread owns the one state. The picture draws a published copy, and its inputs reach the state as latched values.** Inputs and outputs exist on both planes, but the state has one home.
- **Exception:** anything made of pixels lives on the picture side, and sound reads the latest finished snapshot, visibly late.
- **Keep the separate visual process.** It should also render the editor previews. Joint state then survives a picture crash, because it was never there.
- **Both PRs can merge.** av-live needs a return path before dispatch.
- **Prove the idea first with one module, "Shape"**, in a throwaway tool: no process, no GPU work, no editor UI.

## 1. What a pillar can be
Assumptions (estimates unless marked): 48 kHz, 256-frame callback = 5.33 ms; block = 64 samples = 1.33 ms; device output 5-11 ms after the callback; one queued frame; panel 5-10 ms; pump thread 1 ms. "GPU pixels" adds up to one frame of rendering and one until the result is noticed.

| Path | 60 Hz | 144 Hz |
|---|---|---|
| State computed in the callback, to visible | 22-45 ms | 12-25 ms |
| Value computed on the picture side's CPU, to heard | 5-18 ms | 5-18 ms |
| GPU pixels, to heard | 22-51 ms | 12-32 ms |

Sound itself is heard 5-11 ms after the callback, so the visible lag against the sound is smaller than row 1. Runtime values also ramp for `RAMP_MS`, which equals the 15 ms crossfade (compile.rs:270).

| | (a) Audio owns | (b) Picture owns | (c) Both run the same step | (d) Simulation thread |
|---|---|---|---|---|
| Can | Sample- or block-exact sound; both planes push the state; picture may die and return | Use real pixels, large fields, shaders | Show huge detail from few events | Physics too heavy for the callback |
| Cannot | Hold images or thousands of interacting bodies | Give tight timing; notes land on frame edges | Survive a lost event without a resync; take picture input unless it goes through audio first; match CPU and GPU floats exactly | Be sample-exact without look-ahead; it adds a third clock |
| To the picture | Row 1 | 1 frame + panel | Row 1 | Row 1 + up to 1 step |
| To the sound | 0 | Row 2 or 3 | 0 | About 10 ms look-ahead |
| Overload | Costs callback time, so it needs a hard size limit. A slow picture only skips snapshots | Sound holds the last snapshot | The copies drift apart | Sound holds the last state; count misses |
| Offline and determinism | Deterministic, like any module | Only if rendered in lock-step; GPUs differ | Good on one CPU build | Good only if driven by sample position |

**Use another when:**
- (b): the source is truly pixels.
- (c): decoration only, such as thousands of sparks grown from one collision event and a seed. Never for anything heard.
- (d): only when a wanted pillar measurably misses its callback budget. Do not build it now.

**The engine already has the pattern for (a):**
- Outside audio is handed to both running graphs before each block (patch_engine.rs:1036-1040, compile.rs:2801). Picture inputs can arrive the same way.
- `Module::view` already copies a 128-point cycle out without allocating (module.rs:136, view.rs:7-20).
- Large state crosses a live edit through `carry_from` (module.rs:131-133). `StateBuf` holds only 12 floats (module.rs:47).
- During a crossfade two copies of the pillar run. Only the incoming one may publish, as the feed does now ([bus] patch_engine.rs, `move_probe`).

## 2. Five pillars

| Pillar | Verdict |
|---|---|
| **Shape** (waveform = line) | **Best; build first** |
| **Particles** (collisions play notes) | **Works, with limits** |
| **Scanner** (line of the picture = waveform) | **Works with visible lag** |
| **Loop** (echo and trail) | **Keep as a pair, not joint state** |
| **Macro, sequencer, clock** | **Drop as pillars** |

- **Shape.** Use *scanned synthesis* (a known technique, from memory): a ring of about 128 masses moves slowly enough to see, and is read at audio rate as the waveform. What you see is what you hear.
  - A plain vibrating string would flicker: 110 Hz motion sampled at 60 Hz aliases.
  - Sound in: pitch, gate, pluck. Sound out: audio. Picture in: a pushing point and its force. Picture out: the line.
  - Cost: a few us per block for 8 voices (estimated). High notes need smoothing of the shape, or they alias.
  - Make it voice-rate. A global module fed by a keyboard gets the *average* over voices (compile.rs:6, :2738), so its pitch would be wrong. A chord then shows several lines.
- **Particles.** About 64 bodies stepped once per block on the audio thread: roughly 2,000 pair checks, 2-4 us (estimated). Collisions are exact to 1.33 ms.
  - Only `midi.in` spreads notes over voices (compile.rs:1297-1303), so a collision output is one gate and pitch at a time. Either accept that or give the module its own small voice bank.
- **Scanner.** Type (b). Pitch and gate stay tight; only the tone follows the picture 22-51 ms late at 60 Hz. Fade between snapshots. Good for slow timbre, bad for rhythm.
- **Loop.** A 4 s audio line (delay.rs:18) and an image buffer cannot be one state. They can share time, feedback and tone (tone darkens the echo and blurs the trail).
  - A true visual echo repeats the image at the echo time. 375 ms of 1920x1200 at 16-bit float is about 415 MB, or 104 MB at half size (calculated). Use half size or less.
- **Macro, sequencer, clock.** They fail SPEC-D's own test: they make nothing on the picture plane. They are through-wires, which should still feel first-class.

## 3. Processes

| | Separate process, two-way | One process, render thread | Previews in kabl-ui + separate output |
|---|---|---|---|
| wgpu error or panic | Sound plays on; restart the picture | **Sound dies** | Output: plays on. Preview: **sound dies** if wgpu runs inside kabl-ui |
| Driver segfault | Sound plays on | **Sound dies** | Same split |
| GPU hang | Audio thread runs on; the editor may freeze, since it shares the GPU | Same, and the hung thread cannot be killed | Same as separate |
| Live previews | Need a frame copy | Easy only after moving egui to wgpu | Easy, but the graph is evaluated twice |
| Feels like one program | Yes, if kabl-ui starts, places and restarts it | Yes | Yes |

- Release is `panic = "abort"` (Cargo.toml:14), and wgpu's default error handler panics (wgpu-29.0.4 src/backend/wgpu_core.rs:685-687). A bad user shader could therefore end the music in-process.
- Today is not risk-free either: the editor already draws with GL inside the audio process (ui/Cargo.toml:12-14).

**Recommendation: one visual process that also paints the previews.**
- It draws small preview frames, reads them back into shared memory, and the editor uploads them as ordinary egui textures. The graph runs once, glow stays, and no shader code enters the audio process.
- A 960x600 preview at 60 Hz is about 138 MB/s (calculated). Expect 2-3 frames of delay (estimated).
- For *signals*, shared memory is not needed at first: two pipes (stdin and stdout) are enough. Whatever arrives must be checked for range and NaN before sound uses it.

**What the kill test still answers:** whether a dead or frozen child leaves the sound alone; the xrun cost of real GPU load; real event-to-GPU latency.
**What it does not answer:** a GPU hang (`kill -9` and SIGSTOP are not one), the return path, readback, previews.

**Changes to av-live.md:**
1. Add a return pipe: one picture value moves one filter cutoff. This needs `crates/telemetry` and `crates/engine` in scope (now out, line 16).
2. New proof: on kill or freeze the value holds, with no click, NaN or stuck note. Measure the round trip in both directions.
3. Add an endless-loop shader run. It can freeze the owner's desktop, so it needs his agreement.
4. Drop the `KABL_AV_PANIC` control (lines 35, 65): `panic = "abort"` already gives that answer.
5. Restart the child once after it dies and check that the picture resumes.
6. Change the D-04 question to "is two-way over pipes good enough?".

## 4. What survives

| Slice | Verdict |
|---|---|
| **av-bus** (#416) | **Keep, merge.** Sample-exact events, per-block draining and the clock pair are needed in any design |
| **av-bus-start** | **Keep as is.** The first beat matters in any design, and CI does not cover `av` today |
| **av-visual** (#419) | **Keep, merge.** Its window, clock mapping, feedback passes and metrics carry over; both looks and `Scene` are throwaway |
| **av-live** | **Keep with the changes above** |

Later changes to av-bus, none blocking the merge:
- The fixed `TAPPED` list ([bus] telemetry.rs:20-28) becomes a list from the compiler: only the outputs that cross.
- Add a `State` record kind for pillar snapshots. One 32-byte record can carry six floats, so 128 points take 22 records, sent as a group like `Table`. Old readers skip unknown kinds ([bus] telemetry/src/lib.rs:114).
- Cost now: +10.33 us median on a 158 us block (measured by its builder on a busy machine). Of about 86,000 records in 30 s, 78,750 are scalars, so sending only used outputs should cut it.

Later changes to av-visual: it blocks until the GPU finishes every frame ([vis] gpu.rs:588-591). Fine for measuring, wrong for the product, and it would wait forever on a hang. No hardware GPU has run it yet; its PR has llvmpipe numbers only.

**Neither merge is a mistake.** Nothing touches the patch format or the editor, and the feed is off by default. When I looked, some CI jobs on both PRs were still running (`test` and `windows` among them).

## 5. Patch format and compile
**Ports.** Leave `PortType` (info.rs:31) alone. Keep picture ports in a second table, looked up by kind beside `info_for` (registry.rs:246), so the 54 static `ModuleInfo`s and the code-module interface stay untouched. This matches D-06 option B. Picture types: value, event, points, image. Images never cross to sound.

**Module trait.** Add two methods with empty defaults: `receive` (latched picture values before a block) and `publish` (a fixed-size copy after it). Existing modules do not change. The rule: *everything that crosses has an audio half*. For a picture-only module that half just latches its outputs, like `audio.in`, so cable amounts, routes and patterns work unchanged.

**Compiler.** Split the patch first: an audio sub-patch and a visual plan. This is required, for two reasons:
- An unknown kind is a compile error today (compile.rs:1007-1012).
- `runtime_changes` asks for a full recompile whenever the module count differs (runtime.rs, `runtime_changes`), so adding a picture node would crossfade the sound. Diff the audio sub-patch instead.

**Undo log.** One log for both planes. `AddModule`, `Connect` and `SetParam` name kinds and ports as text (op.rs:54-121), so no new op is needed at first. `pos` can serve as the shared position SPEC-D wants. Picture kinds need a new schema number. `schema_for` already picks the lowest version that fits (format.rs:39-44), so audio-only patches would keep opening in older builds.

**Cycles across the planes.** Inside the audio graph a loop already gets one block of delay (compile.rs:15-32). Crossing cables should never enter that search. Every picture-to-sound cable gets a fixed, declared delay D:
- A value from the frame at sample position p applies at the first block at or after p + D.
- Proposed D: 1024 samples (21.3 ms) for CPU values, 3072 (64 ms) for GPU pixels. These are estimates; set them from measured p99.
- A late value applies on arrival and is counted. Until then the last one holds.
- Offline rendering uses the same D, so a live run without misses matches it for CPU values. GPU pixels may differ between machines.
- Hand movements in the editor bypass this and go straight to the audio queue.

## 6. Order of work

| # | Slice | On screen | In the ears |
|---|---|---|---|
| 1 | **Shape proof**: a throwaway example in `tools/`, one process, egui line. Register the kind outside the catalogue, as `sound` is (registry.rs:174-176) | A line that bends when a note plays and when the mouse pushes it | The tone changes with exactly that bend |
| 2 | **av-live, two-way** | An ADSR drives brightness; the picture is killed and returns | A picture value moves a filter; sound never stops |
| 3 | **Shape and Scanner across the process** | Full-quality line; a scan line over a moving image | Tone follows the image, with the lag measured |
| 4 | **The split in the real patch**: save, load, undo, offline render | Picture nodes in a real file | Adding a picture node does not touch the sound |
| 5 | **Particles** | Bodies collide, sparks fly | Each hit is a note |
| 6 | **Previews in the editor**, only after concept D is approved | The live picture inside the plane | Unchanged |

av-bus-start can run beside slice 1.

**Slice 1 is the kill test for the idea.** Show the owner three unlabelled versions: true, line taken from another voice, and line 100 ms late. If he cannot tell them apart, or does not care, stop building pillars and ship good through-wires. An offline clip can come first (`tools/examples/av_proof.rs` is the pattern), but only the live version tests the feel.

## 7. Risks and unknowns
- **Biggest risk is musical:** Shape may look right and sound dull. Slice 1 exists for that.
- **Callback budget:** a pillar runs twice during each crossfade. Dense plugin sessions have already gone over (audit: 5.49 ms against a 5.33 ms period).
- **Shared GPU:** the laptop's Iris Xe serves both the editor and the picture. A heavy shader may make the editor stutter even when sound is safe.
- **Frame-rate notes:** gates made by the picture land on 16.7 ms steps at 60 Hz. Offer quantising to the clock.
- **Feedback across planes** can run away. Knob targets are clamped (compile.rs module doc); direct jacks need their own limit.
- **Plugin:** visuals stay standalone-only (D-05).

**Not verified in code:**
- Every latency marked estimated, including the 5-11 ms device output.
- CPU costs of Shape and Particles, and preview cost.
- How this Intel driver recovers from a GPU hang, and whether the editor survives it.
- Whether `tools/` can reuse the existing audio-device code for slice 1.
- How the UI, composites and CLAP code react to a kind with picture ports.
- PR figures are the builders' reports; I did not rerun them.
