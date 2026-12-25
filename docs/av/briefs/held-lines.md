# held-lines: the picture shows what is being played

## Task
The owner played the first build with the picture. His words: "Mashing A duplicates it", and then: "do we really want to keep a "buffer" of notes? Or just whats being played right now, either held or last started ringing". Today every new strike of a released key takes another voice, and the picture keeps a line for each voice until it rests, 3 to 4 seconds after it can no longer be heard. This slice makes the picture show the playing, not its echo.

The rule, agreed with him on 2026-12-25:
1. While keys are held: one line for each held note, and no other.
2. A key let go while others are held: its line fades out quickly and the others take its room.
3. Everything let go: only the note that began last stays, alone and at full size, and fades with its sound. When it is silent only the quiet mark is left.
4. The same note struck again: the same line, struck again, never a second one.
The sound does not change: the older notes ring on unseen.

## Branch
claude/held-lines, from origin/claude/av-main

## Requires
`line-pitch` merged into `claude/av-main`.

## Scope
In: crates/visual/src/lines.rs, crates/visual/src/lines.wgsl, crates/visual/src/scene.rs, crates/visual/src/gpu.rs, crates/visual/src/main.rs, crates/telemetry/src/**, crates/engine/src/telemetry.rs, crates/engine/tests/telemetry.rs
Out: `crates/modules/**`, the voices and how notes choose them, `crates/ui/**` except tests that count records in `app/av.rs` (ask first), the look of a line, `docs/**`.

## Facts
Read on 2026-12-25, before `line-pitch` was merged. Check them against the merged code first.
- A line carries: voice, module's slot, pitch in 1/16 semitone, gate high, resting, sounding. A sounding voice sends one every 4 blocks (5.3 ms), a resting one about 10 a second.
- `crates/visual/src/lines.rs` keeps a `Strand` per module and voice, with a lane (middle, height), a light, and smooth moves of at most 0.3 s. Ringing strands get 0.3 of a lane and less light today.
- The Shape piece's envelope: release 700 ms; a voice rests one second after its envelope is at 0 and its line is almost still.
- The records hold no loudness of a voice. If rule 3 needs it, the engine already takes the maximum over a voice's wired envelopes for every look (`LineTap`), and `held` has free bits; a level in a few bits is allowed, stated in the PR.

## Constraints
- "Same note" means the same Shape and the same pitch within half a semitone at the strike. A bend or glide does not make another note.
- A hold shorter than a frame is still seen: the last note rule shows it.
- The rule holds per picture, not per Shape: with two Shapes, held notes of both are shown; when nothing is held in either, the last begun of all.
- The fade under rule 2 takes at most 0.15 s, the room is taken within 0.3 s. Under rule 3 the light follows the loudness of the voice; the line's shape stays the received one to the end.
- No flicker at fast repeats of a key, at legato, or when a sequencer's notes leave a gap of a few milliseconds: with everything let go for less than 0.05 s nothing visible changes.
- A drone or a Shape whose gate is always high counts as held. A Shape with no gate cable that sounds counts as the last note.
- The picture's code should get smaller where the lanes for ringing voices go.

## Edges
- One key at 10 strikes a second; two keys in turn; a trill; a chord let go one key after another, and all at once (the last begun stays; if several began on the same sample, the highest).
- A held chord with one note struck again on top.
- 16 held voices; a voice taken over by another note.
- A live edit, a new piece, a restarted picture while notes are held or ring.
- A push on the line while nothing is held.

## Deliverables
- PR to `claude/av-main`; a clip of about 15 s with sound from the real program on a stream the engine sent: mashing one key, two keys in turn, a chord built up and let go, a sequence with short notes. In scratch, paths in the report.

## Done means
Tests are in `crates/visual` unless another place is named, and drive the picture with lines as the engine sends them.
1. Mashing one key 20 times shows one line at every frame; the test fails if a second one has light at any time.
2. A chord of n held keys shows n lines, also right after other notes were let go; fails if a released one still has light 0.15 s after its release or room 0.3 s after it.
3. All let go: one line, the last begun, reaches full size within 0.3 s and is dark within 0.1 s of its voice's silence; fails if it stays longer or goes earlier than the sound.
4. Repeats, legato and sequencer gaps under 0.05 s: fails if the light of the shown note dips by more than a tenth.
5. The edges above for edit, new piece, restart and two Shapes each have a test.
6. The points drawn are still the engine's, the order is still by pitch, broken input is still harmless: the existing tests keep their assertions, except those that state the old rule for ringing voices, named one by one in the PR.
7. Nothing allocates and the sound is the same if the engine side changed.
8. Nothing else moved: `cargo tree -p kabl-ui | grep -c kabl-telemetry` prints 0; `cargo test -p kabl-telemetry -p kabl-visual`, `cargo test -p kabl-engine --features av --test telemetry`, `cargo test -p kabl-ui --features av --bin kabl-ui` pass; clippy with `-D warnings` is clean for the workspace and for `kabl-ui` with `av`.
