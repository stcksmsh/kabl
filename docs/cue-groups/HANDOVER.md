# Handover: kabl 1.0 · cue groups + Perform UX + KeyLab control

Decided by Kosta, 2026-12-05. Basis: `origin/master` snapshot 2026-12-04. **This ships in 1.0**: an explicit exception to workstream 0's "no new features"; tag rc.3 after it lands.
Mockups (visual reference only, the spec below wins): https://claude.ai/artifact/XN6eiPDNFGunwS3h95fauL, page "1.0". Ignore page "After 1.0" (sets, takes): not for this work.

## Rules for the whole job
- Golden render hashes of all existing presets stay unchanged, except Gantry in slice 9 (regenerate on purpose).
- No schema bump: stay schema 8, new param keys only.
- Keep today's behaviour exactly: click = launch at the boundary with morph (default 4 beats), double-click / double-tap (0.3 s) = jump macros, a new morph starts from the macro's current value, launches are runtime commands (not in the op log).
- Anything marked **verify**: check a primary source (Arturia docs, our code) before coding. If it can't be confirmed, drop it and report. No guessing.
- One slice = one PR, mergeable alone.

## 1. Data model
- **Group** = lane of mutually exclusive cues. Launching a cue in group G leaves other groups alone.
- **Group 0 = Sections** (always exists). A section is a normal cue in group 0 that can also **pick** one cue per other group.
- Up to 4 part groups (1..4). `CUES` 8 → **32** (N stays a stable id; display order = existing reorder, within each group).

New keys on the first `cues` module:

| key | meaning |
|---|---|
| `cue<N>.group` | 0..4. **Absent = 0** |
| `cue<N>.pick.<G>` | section only: cue N' launched in group G with it. Absent = group left alone |
| `group<G>.on` | part group exists (G = 1..4) |
| label `group<G>` | group name (default "Group G") |

- Group colour: fixed palette by index (UI only, not stored).
- Target ownership is derived: a seq / drum.grid / macro belongs to group G if a cue in G sets it. Two groups setting one target → editor warning, not an error.
- Timing, clock and morph stay per cue.

**Section launch**: one `Launch` = section's own targets ∪ every picked cue's targets. Clock, timing and morph = the section's. If the section and a pick set the same target, the section wins (the editor prevents this anyway). The union must fit 16 seq + 16 macro targets; the editor refuses a pick that would go over. Double-tap a section = jump over the union. A section launch also sets each picked group's active cue.

**Runtime (UI, not saved)**: `active[G]` = last launched cue in G (directly or via a pick); cleared on load. Pad states Ready / Queued / Playing also work for macro-only cues. **Verify** the current `standing()` first: the pack says macro-only cues never show Playing, but the Gantry screenshot shows "Peak · Playing".

**Migration**: no code. An old preset has no group keys → every cue is a section without picks → identical behaviour and audio.

## 2. Perform page
Two columns (≥ 520 px tall): **left 300 px** = Transport, then Sequences. **Right** = Macros (sized to its knobs, not 390 px), then **Cues**. Narrow: transport, macros, cues, sequences as rows.

Cues card:
- Header: `CUES` · `Now <section> · <group> <n> · …` · `Next <cue>` + 4 beat dots counting down to the boundary (only while something is queued) · timing chip ("Next bar").
- One row per lane: Sections, then each part group. Row label = colour dot + name. Pads in an 8-column grid; only existing cues, no empty slots.
- Pad: name. State word only for Playing / Queued. Playing = filled. Queued = outline + progress bar along the bottom. Idle = no text.
- Group cue pad name shows its number (`3  Broken`).
- Section pad shows one coloured dot + cue number per group it picks (`● 3  ● 4`). Hovering a section outlines those cues in their rows.
- Old flat presets: only the Sections row. No "add group" on Perform.

Off the face (into tooltips, mapping view or the Rack editor): "Ready" text, empty pads, pick text, macro destination lines, CC badges, controller badges, footer hints, decorative coloured card borders. Colour means group only. Sequences lanes take their group's colour (grey if no group owns them).

Macros card: knob, value, name only.

**Mapping view**: top-bar toggle "KeyLab · show mapping". On = yellow badge on every control with a hardware binding (pads A1-B8, E1-E8 on macros, E9 on BPM, transport). Off = clean page. Not saved in the patch.

## 3. Rack editor (drawer › Routing › Cues)
- Groups list: add / rename / delete (max 4). Deleting a group moves its cues to Sections in one undo step.
- Each cue: group dropdown. Each section: one pick dropdown per group ("keep" or a cue).
- "Add cue from what plays" in a part group captures only the targets that group owns; the first cue of a new group asks which sequencers / drum grids to include.
- Target counter `seq n/16 · macro n/16` per section; conflict warnings.

## 4. KeyLab Essential mk3 (only when detected by port name; learned mappings always win; CLAP: learned only, as today)

| control | job |
|---|---|
| Pads bank A 1-8 | sections 1-8 (as today: notes 40-43 / 36-39, ch 10) |
| Pads bank B 1-8 | 1-2 groups: top row = group 1 cues 1-4, bottom = group 2. 3-4 groups: column = group, top/bottom = cues 1/2. **Verify** bank B notes; if bank B can't be told apart, report back (fallback: pads follow the focused group) |
| Encoders 1-8 | macros 1-8 of the first macro module. **Verify** CCs + relative/absolute in User mode, and what `knob_maps.rs` already does |
| Encoder 9 | tempo, fine steps. **Verify** mode |
| Faders 1-8 | no default (learnable) |
| Fader 9 | master output level. **Verify** `out` has a level param |
| Play / Stop / Rewind / Loop | Run-Stop / Stop / Restart / Cancel queued (`btn.run`, `btn.restart`, `btn.cancel`). **Verify** what they send outside DAW mode; drop any that need the DAW protocol |
| Record, screen, main encoder, context buttons, pad LEDs, pad pressure | nothing in 1.0 |

`btn.cue.<N>` learning works for N up to 32. Tap = launch, double-tap = jump, on both banks.

## 5. Slices (order: 1 ∥ 2 → 3 → 4 → 5 ∥ 6 → 7 → 8 → 9 → 10)
1. **Layout + declutter**: move cues under macros, sequences to the left column, compact macros, remove the off-face items. UI only. Done when: old presets look like the mockup's flat variant; hashes unchanged.
2. **Model**: `CUES` 32, `cue<N>.group`, `group<G>.*` parse / save / undo; cleanup when a module or group is deleted. Done when: every existing preset round-trips byte-identical; no behaviour change.
3. **Group runtime**: `active[G]`, Queued/Playing for macro-only cues, exclusivity.
4. **Section picks**: `cue<N>.pick.<G>`, merged launch, section-wins rule, limit check, jump over union. Engine untouched.
5. **Cues card**: rows, Now/Next header with beat dots, pick dots, hover preview.
6. **Editor**: groups list, dropdowns, scoped capture, counters, warnings.
7. **Pads bank B** + `btn.cue` up to 32; standalone + CLAP tests.
8. **Mapping view + KeyLab defaults** (verified rows only).
9. **Gantry rework**: groups "Drums" (drum.grid id 47 banks) and "Stab" (**verify** which seq id is the stab: 4, 11, 17 or 24), new bank content in the generator, sections Intro/Build/Drop/Break/Peak pick them. Regenerate Gantry hash + clips. Kosta signs off by ear.
10. **Docs + acceptance**: README/composition media, lessons and E3 text that describe the Perform page, `ACCEPTANCE-V1.md` items (groups, pads, mapping view, migration). Then tag rc.3.

## Out of scope (after 1.0, don't start)
Takes (recording / editing / render), set mode, momentary cues, chained sections, pad LEDs / screen, faders as group levels, per-target morph lengths, group timing defaults, Ableton Link.

## Report back
Per slice: PR link, hash check result, and every **verify** item answered with its source (file:line or doc page), or marked dropped.
