# shape-proof: one curve you hear and see

## Task
The owner wants kabl V2 to be one audiovisual instrument: an audio plane and a visual plane, joined by "pillar" modules with one shared state. Before any of that is designed into the program, prove the smallest pillar: **Shape**, one curve that is heard as the waveform and seen as the line.
1. A throwaway tool plays Shape live: notes from the computer keyboard, the mouse pushes the curve, and the sound changes with exactly that bend.
2. A blind comparison shows whether the shared state matters: the true line, a line taken from another voice, and the true line 100 ms late.
3. An offline render makes a clip of all of it, so the owner can judge from their phone first.

## Branch
claude/shape-proof, from origin/claude/av-main

## Requires
Nothing.

## Scope
In: tools/examples/shape_proof.rs, tools/Cargo.toml, Cargo.lock
Out: crates/**, patches/**, CI files, every existing tool

## Facts
Read on 2026-12-21.
- docs/av/PILLARS.md in the main checkout (/secondary/Programming/Github/kabl-av/docs/av/PILLARS.md), sections 1 and 2 "Shape", is the reasoning behind this. Read it first. Its costs and latencies are estimates.
- Method: scanned synthesis. A closed ring of about 128 masses with springs, damping and a pull towards rest moves slowly enough to see (below about 15 Hz), and an oscillator reads the ring as its waveform at the pitch of the note. A plain vibrating string is wrong here: 110 Hz motion shown at 60 Hz aliases.
- High notes read the ring in large steps and alias. Smooth or band-limit the read table by pitch.
- Each voice has its own ring, so a chord shows several lines.
- `tools/examples/av_proof.rs` is the pattern for an offline picture-plus-sound clip (how it draws, writes frames and calls ffmpeg). `tools` already has egui, eframe (glow), rtrb, hound, image, kabl-engine and kabl-modules.
- `cpal` 0.18.2 is in Cargo.lock through kabl-ui and kabl-standalone; adding it to tools/Cargo.toml with that version adds nothing new. `tools` is not in the default workspace set: build with `-p kabl-tools`.
- crates/modules has an ADSR, delay and reverb whose structs can be used directly if that is less code than a plain envelope. The sound must be good enough to judge the idea: soft attack, stereo, a little space, no harsh aliasing, no clicks.

## Constraints
- The ring lives and is stepped in the audio code only, once per 64-sample block, sample-exact note starts. The picture gets a copy of it through a bounded ring buffer; the mouse push reaches it as a latched value through another. No lock, allocation or system call in the audio callback.
- One example file, no new crate, no module registered in kabl, no patch format, no kabl screen. Least code that works; it will be thrown away.
- Look: dark, near-black background, one glowing line per voice, colour by pitch, slow trail. No labels over the picture except a small help line that `H` hides.
- Never play on the default output from an agent. For any run that opens audio: check `pactl list short sinks` for `kabl_agents` (missing: report BLOCKED), run with `env PIPEWIRE_NODE=kabl_agents PULSE_SINK=kabl_agents`, and confirm with `pactl list sink-inputs`. Windows only under `xvfb-run`, never on the real display.
- Cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4`; if the command is not on PATH use ~/.claude/plugins/cache/nonslop/nonslop/0.2.109/cli/nonslop. Never set CARGO_TARGET_DIR, never `cargo clean`. Send long output to a file.
- The shared target dir can hand you another checkout's compiled code (cargo decides by file time). Right before each local test, clippy or binary run you report, run `git ls-files -z '*.rs' | xargs -0 touch` in your worktree. CI builds from scratch and is the proof; say which items only a local run covers.
- `git commit -s`, with a body that says why and a blank line before Signed-off-by. No Claude attribution, no session link. PR body through `gh api`. Never `git add -A`.
- Write nothing under /home or /tmp. Scratch is /secondary/Programming/Github/kabl-av/.claude/tmp/shape-proof/. Keep only the clip and the stills there at the end; the coordinator collects them.

## Edges
- No audio device: one clear line on stderr and exit 1.
- More notes than voices: the oldest is taken over without a click.
- The ring must not blow up under a strong or held push: values stay bounded and finite.
- Window resize and focus loss: held notes are released on focus loss.

## Deliverables
- `shape_proof`: live window. Keys of the bottom two letter rows play notes, `Z`/`X`-style octave change on keys of your choice, mouse drag pushes the nearest line, `1` `2` `3` switch between the three versions in an order shuffled at start and not shown, `R` reveals it.
- `shape_proof --render OUT_DIR`: a 40 to 60 s clip, 1280x720, 60 fps, H.264 plus AAC, small enough for a phone (under 25 MB). First a slow phrase of single notes with the curve visibly bent by a scripted push, then chords, then the same short phrase three times as versions A, B and C, each marked only with its letter. Which letter is which goes into the PR body, not the clip.
- Two stills from the clip.
- PR to `claude/av-main` with the measurements below and the exact command for the owner's live run.

## Done means
1. The line is the sound: a test takes the published ring and the audio of the same moment for one held low note, reads the ring at the note's pitch, and gets the rendered waveform within 1 % RMS before the space effect: `cargo test -p kabl-tools --example shape_proof the_line_is_the_sound`. It fails when the picture is fed from another voice.
2. A push changes both, and nothing blows up: test `a_push_bends_line_and_sound`, with a maximum push held for 60 s staying finite and within bounds.
3. The audio callback path allocates nothing across note starts, voice stealing and pushes: test `nothing_allocates`.
4. No harsh aliasing: for a note near 2 kHz at 48 kHz, energy that is not at a multiple of the note's frequency is at least 50 dB below the total: test `high_notes_stay_clean`.
5. `shape_proof --render DIR` writes the clip with sound and picture in it: `ffprobe` shows both streams, 40 to 60 s, under 25 MB, and the audio peaks below -1 dBFS.
6. The live window runs 20 s under `xvfb-run` on the `kabl_agents` sink and exits 0, and the time per 256-frame callback with 8 voices is measured in release: median and p99.9 are in the PR.
7. `cargo clippy -p kabl-tools --example shape_proof -- -D warnings` is clean.
