# Kit nested, app side: kits play in the app, take the keyboard and open from disk

## Task
Background. A piece can hold a `sound` module (a "part") that names a preset, and a drum kit: a `kit` module plus one `kit.slot` per drum, each naming a hit preset. The engine plays neither directly: `kabl_engine::sound_ref::expand_for` first replaces them by copies of the presets' modules. After kit-nested, a part may also name a preset that holds a kit, and has jacks per slot such as `gate.2` and `out.2`.

This is split from kit-nested because it stands alone: there a kit part already plays in the app, since a `sound` module already triggers the expansion. Missing are three things around it. (Warnings in kabl-render are the separate slice claude/kit-render-warn.)

1. The app expands a document only when it holds a `sound`, so a piece with only an inline kit is silent. Make kits and slots count.
2. The keyboard plays one part at a time. Make an inline kit a candidate, and make a part whose slots are sequenced not one.
3. Four places compile the document without expanding it. They refuse a patch with a cable at `gate.2` of a part. Make them compile the expansion.

## Branch
claude/kit-nested-ui, from origin/master

## Requires
kit-nested (claude/kit-nested) merged.

## Scope
In: crates/ui/src/control.rs, crates/ui/src/library.rs, crates/ui/src/composites.rs, crates/ui/src/inspect.rs, crates/ui/src/app/audio.rs, crates/engine/src/sound_ref.rs, crates/engine/src/kit.rs, crates/ui/tests/sound_ref_play.rs, crates/ui/tests/composite_refs.rs, crates/engine/tests/kit.rs, docs/decisions.md
Out: any drawing of a kit (part_card.rs, rack), crates/ui/src/browser.rs, crates/ui/src/sound_preview.rs, crates/clap/**, crates/core/**, patches/**, crates/kabl-render/** and Cargo.lock (slice claude/kit-render-warn works there)

## Facts
kit-nested is merged as c78ba82e. All read at 118d4b97 (before it), not run. Line numbers in crates/engine will have moved.

crates/ui/src/control.rs:
- `has_references` (516) is true only for a `sound`. `expanded` (262), `Delivery::new` (160-161) and `deliver` (596) ask it. When it is false the raw document is compiled, and a raw `kit` and `kit.slot` are silent stubs.
- `uncabled` (521) accepts only a `sound` with an entry in `sounds` and no cable at `gate`, `pitch` or `velocity`.
- `keys_part_with` (542) gives the keyboard to the selected module if it is `uncabled`, else to the last one while it still expands, else to the first in rack order that expands. "Expands" is `kabl_engine::sound_ref::expands`, which knows only `sound` modules.
- `Delivery.linker` is public, so a test can set its own library of presets.

crates/engine:
- `expand_for(doc, linker, keys)`: `keys` is the id of a part or of an inline kit. An inline kit with a cable at its own `gate`, `pitch` or `velocity`, or at any slot's `gate` or `open`, does not hear the keyboard (`expand_kit` in crates/engine/src/kit.rs, 159-162 at 118d4b97).
- `members(doc)` in crates/engine/src/kit.rs (94) gives the slots of each kit. After kit-nested, `Linked.kit` is the kit's id in a preset, or `None`.
- Compiling refuses the whole patch (`UnknownPort`, compile.rs:1537) for a cable at a jack a module does not list. A `sound` lists only `gate`, `pitch`, `velocity` and `out`. A route into a part's value is refused too (`UnknownParam`). The expansion moves or removes both.

Places that compile the raw document:
- crates/ui/src/library.rs:465, in `read_patch_scoped`: every open of a saved patch. The error is "the patch doesn't build".
- crates/ui/src/composites.rs:104, `compile`, used by every composite edit (112, 438, 608, 633).
- crates/ui/src/inspect.rs:556, `engine_output`, the inspector's "played output".
- crates/ui/src/app/audio.rs:346, `AudioHost::start`: a failure there leaves the app without audio. `Delivery::new` marks such a document so that the first delivery compiles its expansion.
- crates/clap/src/lib.rs:303 and 514 already expand. crates/ui/src/sound_preview.rs:142 compiles raw too; the browser slice handles auditions of kits.
- `kabl_ui::library::linker()` (library.rs:302) is the process's shared linker. It reads and caches preset files and must not run on the audio thread. All four places run on the UI or a loader thread.
- PR #437 (claude/compare-sounds-2, open on 2026-12-22) changes `commit`, directly below `compile` in composites.rs. A small merge conflict is possible.
- crates/ui/tests/library.rs, near 1465, needs a patch with a cable at `no_such_port` of an `out` module to stay `Uncompilable`.

Checked and fine, nothing to do: the lists of who uses a Sound and the delete prompt read every entry of `PatchState.sounds`, so slots are counted (library.rs:375, browser.rs:4093 and 4237).

## Constraints
- `has_references` is true for a `sound`, a `kit` or a `kit.slot`.
- `uncabled` accepts two kinds. A part: as now, and also no cable at a jack starting with `gate.` or `open.`. An inline `kit`: no cable at its `gate`, `pitch` or `velocity`, nor at `gate` or `open` of a slot cabled to it. Cables at `velocity`, `accent`, `velocity.<slot>` or `accent.<slot>` of a slot do not count, as in the engine.
- `expands` is true for an inline kit that is expanded and has at least one slot that plays, and for a part on a kit preset only when at least one of its slots plays. One helper in crates/engine/src/kit.rs serves both: a preset's state is a `PatchState` like any document.
- Selecting a `kit.slot` does not move the keyboard. The kit card slice may change that.
- The four compile sites compile `kabl_engine::sound_ref::expand(doc, &crate::library::linker())` with everything else unchanged (scope, voices, error texts). The document itself is never changed or saved expanded.
- No new dependency.
- No allocation on the audio thread, and an edit of a slot's value while playing stays a runtime value.
- Existing golden renders untouched.
- Start no cargo run before 22:20 local time on 2026-12-22: a benchmark is measuring on this machine. Read and write code until then.
- Cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4` (if that says heavy is unknown, call /home/stcksmsh/.claude/plugins/cache/nonslop/nonslop/0.2.114/cli/nonslop instead). Never set CARGO_TARGET_DIR, never cargo clean. Run tests per target. Send long output to a file and read its end.
- Every checkout has its own build folder (kabl-target/checkouts/<hash>). Build only the targets you need, and never delete another checkout's folder.
- `git commit -s`, every commit with a body that says why and a blank line before Signed-off-by. No Claude attribution and no session link. Set the PR body with `gh api`. Never `git add -A`, never force-push, never merge.
- Write nothing under /home or /tmp. Scratch goes in /secondary/Programming/Github/kabl/.claude/tmp/kit-nested-ui/, deleted at the end. Run tests that use temporary folders with TMPDIR set to that folder.
- No audio playback, offline renders only. Do not start the app on the default output.

## Edges
- A piece with a part first in rack order and an inline kit: the part has the keyboard and the kit is silent until the kit is selected.
- A piece with only an inline kit: the kit has the keyboard without being selected.
- A kit whose hits are all missing does not take the keyboard by itself, but keeps it while selected, as a missing part does.
- A kit selected while all its slots are sequenced: the keyboard goes to the last or the next candidate.
- A loose `kit.slot` (in no kit) is silent.
- Opening a patch whose parts are all missing on this machine: it opens and is silent.
- A cable at a jack that no module lists, on anything but a part, is still refused on open.

## Deliverables
One PR, no captures. One paragraph in docs/decisions.md, in the section "Drum kits inside a piece": which modules can hold the keyboard, and that checks on open compile the expansion.

## Done means
1. A piece with an inline kit and no part, delivered through `Delivery` with a test library of hits, plays: the compiled graph is not silent after a note. Changing a slot's `level_db` then gives `Outcome::Values`, not a compile. Test `an_inline_kit_plays_in_the_app` in crates/ui/tests/sound_ref_play.rs. Fails on master: the graph is silent.
2. The keyboard rules above hold: only a kit; a part before a kit, then the kit selected; a kit with one slot's `gate` cabled; a part with `gate.<slot>` cabled; a part with only `velocity.<slot>` cabled, which stays a candidate; a kit whose hits are missing. Test `the_keyboard_can_play_a_kit` in crates/ui/tests/sound_ref_play.rs, reading `keys_part` in `UiState` after `deliver`. Fails if a kit is never chosen or a sequenced one is.
3. A saved `.kabl` with a part whose preset is missing, a cable into its `gate.2` and a cable from its `out.2` opens with `library::read_patch`, and `inspect::engine_output` of it returns the `out` module. The same patch also holds an `lfo` route into the part's `m1`, made with `PatchEditor::connect_route` (the rack cannot make one yet: `target_at` in crates/ui/src/lib.rs takes only `knob:` and `in:`; seen 2026-12-22 on db8c4ac6), and it is still in the document after opening. Test `slot_jacks_do_not_stop_a_patch_from_opening` in crates/ui/tests/sound_ref_play.rs. Fails on master with `UnknownPort`. The `no_such_port` test in crates/ui/tests/library.rs passes unchanged.
4. A composite can be made around another module, and duplicated, in a piece with such a cable, and the cable is still in the document after. Test `slot_jacks_do_not_stop_a_composite_edit` in crates/ui/tests/composite_refs.rs. Fails on master with the compile error.
5. `AudioHost::start` compiles the expansion: `grep -n "sound_ref::expand" crates/ui/src/app/audio.rs` finds it at the `PatchEngine::new` call. Opening it needs an audio device, so no new test; the PR says so.
6. `grep -n "hold the keyboard" docs/decisions.md` finds the paragraph.
7. Left over from the review of #446: the sentence in docs/decisions.md, section "Drum kits inside a piece", that a kit part renders bit for bit as the inline kit "unless a hit holds a `noise`, `random` or `arp`" is too narrow. The compiler seeds `seq` and `drum.grid` by module id too (crates/engine/src/compile.rs, about 1814-1826), and modules of the preset outside the hits also get new ids. Correct it after checking the full list of seeded kinds there; `grep -n "drum.grid" docs/decisions.md` finds it in that sentence.
8. Also from that review: `out.<slot>` of a part cabled to an inline kit's `slots` moves that slot into the inline kit and out of the part's own sum. Test `a_slot_of_a_part_can_move_to_an_inline_kit` in crates/engine/tests/kit.rs: the piece compiles, the slot sounds in the inline kit's out and is absent from the part's out. Fails if the slot stays in the part's sum.
9. `cargo +1.100.0 test -p kabl-ui --test sound_ref_play --test composite_refs --test library --test composites`, `-p kabl-ui --lib --bins` (the app module is in the binary), `-p kabl-engine --test kit --test sound_ref`, `-p kabl-clap`, `cargo fmt --all -- --check` and `.github/scripts/clippy.sh` pass.
