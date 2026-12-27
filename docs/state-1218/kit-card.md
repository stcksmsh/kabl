# Kit card: an inline drum kit is one card on the rack

## Task
Background. A piece can hold a drum kit: a `kit` module (K) and one `kit.slot` module per drum. A slot belongs to K by a cable from its `out` to K's `slots`, called its membership cable below. The slot's hit, the preset it plays, is its entry in `PatchState.sounds`. Such an inline kit plays in the app since kit-nested-ui. On the rack it is still a pile of bare boxes: one for K, one titled "Kit Slot" per drum, and a membership cable from each.

This slice draws K and its slots as one card. It is drawing only: values are shown, not edited. Editing slots is the next slice (kit-edit). The card of a kit that a part refers to is kit-refs. The lists outside the rack (Routing, Explain, Inspect, Composites) are kit-card-2, which starts after this one.

What the mockup shows (docs/presets/organisation/kit-in-rack.svg, "In the rack" in docs/presets/ORGANISATION.md 4.5). It is a dark card with a header band ("KIT", the kit's name, "factory · ref"), four macro knobs, then one row per drum under the heads NOTE, HIT, LEVEL, PAN, TUNE, CHOKE, M / S. A row reads "36 C1", a chip "Kick", "0 dB", "C", "0", an empty choke, "M S". A slot with several notes reads "42 44 46", an open note "(wheel: open)", pan "L 10" or "R 25". Each row has a gate jack at the card's left edge and an out jack at its right edge. "Notes in" and "Out (stereo)" belong to the whole kit. "+ Add slot" is below the rows.

1. K's card shows one row per slot, with the mockup's columns and the slot's own jacks.
2. The slots have no face of their own, and the membership cables are not drawn.
3. A slot in no kit is a small card that says so.
4. The kit's card gets the "Keys" tag that a part's card has, and the tag follows the engine's rule on both.

## Branch
claude/kit-card, from origin/master

## Requires
kit-nested-ui (claude/kit-nested-ui) merged.

## Scope
In: crates/ui/src/kit_card.rs, crates/ui/src/rack/mod.rs, crates/ui/src/rack_editor.rs, crates/ui/src/lib.rs, crates/ui/src/names.rs, crates/ui/src/part_card.rs, crates/ui/src/control.rs, crates/ui/tests/kit_card.rs, tools/examples/kit_card_capture.rs, tools/examples/composite_gen/migrate.rs, docs/decisions.md
Out: editing anything in a row, "+ Add slot", removing slots with their kit, copy and paste (kit-edit); macro knobs, the kit's name and "factory · ref", slot jacks on a part's card, the hit chip's menu (kit-refs); crates/ui/src/drawer.rs, explain.rs, inspect.rs, composites.rs (kit-card-2); crates/engine/**, crates/core/**, crates/modules/**, patches/**

kit_card.rs, tests/kit_card.rs and kit_card_capture.rs are new. migrate.rs gets one line, the new `View` field.

## Precepts
Neither docs/PRECEPTS.md nor docs/DESIGN.md exists in this repository (checked at 7cee6147 and on origin/master), so there are no ids to name. In their place: docs/decisions.md, "Drum kits in the engine" (3118) and "Drum kits inside a piece" (3132), and docs/presets/ORGANISATION.md 4.1 and 4.5. If either file exists when you start, read it first and report the ids this slice touches.

## Facts
All read at 7cee6147, the head of claude/kit-nested-ui, not run. "Inferred" marks what was concluded and not seen.

Where the plan and the code differ; the code is right:
- The plan's "macros and columns": an inline `kit` has no params and so no macros (`KIT_INFO`, crates/modules/src/builtins/kit.rs, about 64). Only a kit preset has them. The card has no macro strip.
- The mockup's single "Notes in" jack: `kit` has three inputs for it, `gate`, `pitch` and `velocity`, plus `slots`.
- The mockup's card grows downwards. Every rack face is 340 high (`PANEL_H`, rack/mod.rs:32) in rows 370 apart (`ROW_PITCH`, 34), so a kit grows sideways.
- The mockup draws jacks outside the card. The rack has no such place; jacks sit on the face.

The modules (crates/modules/src/builtins/kit.rs):
- `SLOT_PARAMS` (44-60): note 0..127, default 36; pedal_note and open_note -1..127, default -1 (none); level_db -60..6; pan -1..1; transpose -24..24; choke 0..8, 0 is none; mute; solo; velocity, default 1.
- `kit`: inputs gate, pitch, velocity, slots; one stereo out; 6 units wide. `kit.slot`: inputs gate, open, velocity, accent; one mono `out`. Both have empty `params` in their `ModuleInfo`, so no knob is drawn for them and there is no "+N".
- Neither kind is in `KNOWN_KINDS`, but `registry::info_for` knows both. That is why they draw as bare boxes now, and why crates/ui/tests/geometry.rs, which walks `KNOWN_KINDS`, does not cover them.

The engine:
- `kabl_engine::sound_ref::members(doc)` (crates/engine/src/kit.rs:95) gives the slots of each kit as a `BTreeSet` by id. A slot cabled to two kits is in the kit with the lower id. It looks up both ends in `doc.modules`, so in a document without the kit the slot is in no kit.
- Slots go in id order. A slot that is empty, missing or whose Sound is not a hit is silent. Only the first 24 slots that play are played.
- `Linked.hit` (crates/core/src/sound_ref.rs:89) says a Sound is a hit. `SLOT_KIND` is at line 28 there.
- A cable from `out.<slot>` of a part to K's `slots` moves that slot into K (docs/decisions.md:3136). `members` does not list it.

The rack's geometry (crates/ui/src/rack/mod.rs):
- `UNIT` 30, `JACK_R` 13, `JACK_Y` 316, content zone 52 to 278 on a face at least 480 wide (`WIDE_FROM`, 53) and to 236 on a narrower one. Two jacks need 36.4 between centres, or their pick circles (`JACK_R * 1.4`) overlap (83-84).
- `Placed` (255) is one module's geometry, `Placed::translate` (about 320) moves it and matches every `Decor` variant. The only `Placed` literal is at 1006.
- `layout` (about 431) makes one `Placed` per module of `state.modules`, and packs each row by `rect` width. `Panel::Part(n)` (462, 542, 614) is how a part's card gets its width. `Decor::Part` is set at about 793. A face at least 480 wide gets one row of jacks: inputs from the left, outputs on the plate at the right.
- `Layout::get` (377) searches `mods`.
- `View` (355) is view state that decides geometry. Two literals name every field: crates/ui/src/lib.rs:1051 and tools/examples/composite_gen/migrate.rs:201.

The app's layout (crates/ui/src/rack_editor.rs:86-150, called from lib.rs:6406):
- It calls `rack::layout` with a `PatchState` that holds only `modules`: no cables and no sounds. `members` of it is empty, so membership must be passed in.
- It drops modules of other composite scopes first, then repacks the rows. `items` (151), `drop_plan` (159) and `commit_drop` (199) work on `lay.mods` only.
- Finding, outside this slice (inferred, not run): for the same reason `part_card::count` gets no Sound here and is 0, so a part's card stays 6 units wide in the app, and a macro's cabled outputs that are off its face are not placed. The geometry tests miss it because they call `rack::layout` directly. Do not fix it here; name it under `open:`.

Drawing (crates/ui/src/lib.rs):
- `show_rack` draws `lay.mods` (3058). `draw_module_shapes` (3477) registers the card's click and drag first (`rack_editor::body`), then the drawing. The `avoid` list for the title matches `Decor` variants (3643-3650), the title is a Sound's name only for a `sound` (3656), and the accessibility label is "{info.name} module" (3672). `draw_decor` (about 4963) matches every variant. `part_card::draw` is called at 3781.
- `draw_jacks` (5153) takes one `Placed`: it fills `drawn.ports`, records `in:<id>.<port>` or `out:<id>.<port>`, handles cabling, draws the label above the jack or to its right, counts cables for the rim, and names the jack "{info.name} {label} in, N cables" for a screen reader. `jack_badge` (5110) is the text used when cables are hidden.
- `draw_cables` (5597) skips a jack cable when either end has no entry in `drawn.ports`. So if K's `slots` jack is never placed, a membership cable is not drawn and cannot be hit. Framing the patch goes by `lay.bounds` and `cable_ends` (952-1005).
- `hover_module` (5631) is the first face under the pointer. `touches` (about 5753) lights a cable when one of its ends is the selected or hovered module.
- Showing a module from Explain, or Focus in a cable's menu, finds it with `lay.get(id)` (about 2985, `explain::mark_target` at explain.rs:1498).

Text and names:
- `kit::face::face_font` (crates/ui/src/kit/face.rs:22, `sized` at 58) in the default looks: no text below zoom 0.55; between 0.55 and 0.864 only roles other than Value and Caption, held at 9.5 px, and text that does not fit its place must be left out; everything from 0.864.
- `names::title_by` (crates/ui/src/names.rs:47) names only a `sound` by its Sound. All other lists and titles go through it, with "(1)", "(2)" added when names repeat.
- `browser::note_name` (crates/ui/src/browser.rs:215) gives "C1" for 24 and "C2" for 36, while the mockup and the note map in docs/presets/ORGANISATION.md 4.2 write 36 as "C1". The card uses the app's names, as the rest of the app does: 36 reads "36 C2". Say so in the PR.
- The strings of part_card.rs are plain literals, not locale entries. Do the same.

The Keys tag:
- `control::uncabled` (crates/ui/src/control.rs:526, private) is the full rule: parts and kits, `gate.<slot>` and `open.<slot>`, and the slots' own gates.
- `part_card::uncabled` (crates/ui/src/part_card.rs:210) looks only at a part's `gate`, `pitch` and `velocity`. A part with a cable at `gate.2` would show the tag although the keyboard does not play it. No such jack is on the rack yet, but a file can have the cable.
- The tag is drawn at part_card.rs:236-257 and records `part-keys:<id>`.

Checked, nothing to do: the rack has no minimap, no module search (`add_search` is for adding modules, and lists neither kind) and no keyboard navigation between modules. egui's focus and the accessibility tree follow the widgets that are drawn.

## Constraints
Layout, all in `rack::layout`, so that every user of the layout agrees:
- `Placed` gets `slots: Vec<Placed>`, empty for everything but a kit. Each entry is one slot: its own id and `info`, `face` and `rect` the row, `jacks` the slot's jacks at their places in the row. `translate` moves them with the card.
- A slot whose kit is in the laid-out document is only in that list, never in `Layout.mods`. So bounds, packing, dragging, whole-rack fit, and hit tests skip it without a special case. `Layout::get` finds slots too.
- `rack_editor::layout` passes on the cables that touch a `kit` or `kit.slot` jack, and no others. A slot in another composite scope than its kit then has no kit in this layout, and is a card.
- Rows go down in blocks of five, and blocks go side by side: 1 to 5 slots make one block, 16 make four. Rows are in id order, as in the engine. All slots get a row, also past 24.
- Sizes (chosen here; change one if a check below fails, and say so in the PR): column heads 52 to 68, then five rows 42 high, to 278. Columns of a block: gate 40, NOTE 72, HIT 126, LEVEL 56, PAN 44, TUNE 44, CHOKE 44, M / S 44, out 40, together 510. The card's width is rounded up to whole units, and what is left over goes to HIT. K's own jacks stay where a wide face puts them.
- K's `slots` jack is never placed. K keeps `gate`, `pitch`, `velocity` and `out`.
- An `open` column (40, after gate) is there when a slot of the kit has an `open_note` or a cable at `open`, with a jack only in those rows. `velocity` and `accent` columns (40 each) are there when one of those jacks has a cable anywhere in the kit, or while a chip "Vel / Accent" on the card is on. The chip is view state in `UiState` and `View`, never in the patch. A jack with a cable is always placed.
- Layout constants and drawing are in kit_card.rs, with `Decor::Kit(Rect)` as `Decor::Part` is for part_card.rs.

Drawing:
- NOTE lists note, pedal note and open note, those that are set: "42 44 46"; a single note also has its name, "36 C2". LEVEL "0 dB", PAN "C", "L 10", "R 25", TUNE "+3", CHOKE empty at 0. M and S are lit when set. The hit's name is in a chip.
- An empty slot reads "Empty". A hit that is not found reads "Kick (missing)", a Sound that is not a hit keeps its name; both are muted, and the row's tip says "Hit not found" or "Not a hit, so it is silent".
- The hit's name uses `Role::Label`, so it is there from zoom 0.55. In the compact tier the row shows the hit, the single note's name, and M or S when set. Text that does not fit its column is shortened with an ellipsis (hit) or left out (the rest).
- The rows' jacks are drawn by `draw_jacks`, one call per row, without a label at the jack: the column heads "Gate", "Open", "Vel", "Accent" and "Out" name them. Their accessibility name starts with the hit's name, "Kick Gate in, 1 cable", not "Kit Slot".
- Membership cables do not count: not in the rim of a row's `out`, its cable count, or its badge.
- A kit without slots is one block with "No drums in this kit".
- Tags and chips go in the title line, clear of the title.

Selection, clicks, names:
- A click on a row selects the kit, a drag moves the card, and a right click opens the kit's menu, exactly as on the rest of the card. Only the jacks take their own clicks and drags. Nothing in a row changes a value.
- While the pointer is on a row, that slot's cables light up. A selected kit lights the cables of all its slots. A slot that is selected from elsewhere (Explain, a cable's menu) gets the selection outline around its row.
- `names::title_by` names a `kit.slot` with a hit like a `sound` with a Sound. This gives "Kick" in every list.
- A loose slot is a 6-unit card with its hit's name as the title, all five jacks with labels, and the text "Not in a kit". When its kit is in another composite scope the text is "Its kit is in another composite".
- `control::uncabled` becomes `pub(crate)` and serves both cards. `part_card::uncabled` goes away. The kit's tag records `kit-keys:<id>` and its tip says "The keyboard plays this kit".

General:
- A document without a `kit` or `kit.slot` lays out and draws exactly as before.
- Drawing never edits the patch.
- No new dependency. Existing golden renders untouched.
- Cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4` (if that says heavy is unknown, call /home/stcksmsh/.claude/plugins/cache/nonslop/nonslop/0.2.114/cli/nonslop instead). Never set CARGO_TARGET_DIR, never cargo clean. Run tests per target. Send long output to a file and read its end.
- Every checkout has its own build folder (kabl-target/checkouts/<hash>). Build only the targets you need, and never delete another checkout's folder.
- `git commit -s`, every commit with a body that says why and a blank line before Signed-off-by. No Claude attribution and no session link. Set the PR body with `gh api`. Never `git add -A`, never force-push, never merge.
- Write nothing under /home or /tmp. Scratch goes in /secondary/Programming/Github/kabl/.claude/tmp/kit-card/, deleted at the end, except the captures. Run tests that use temporary folders with TMPDIR set to that folder.
- No audio playback, offline renders only. Do not start the app on the default output.

## Edges
- A slot cabled to two kits: one row, in the kit with the lower id. The other cable is a membership cable too and is not drawn.
- A slot whose `out` also goes elsewhere (a tap to a reverb): that cable is drawn from the row's out jack.
- A route from an `lfo` into a slot's `level_db`: there is no knob to end at, so it is not drawn, as for any control that is off a face (inferred). It stays in the patch.
- A cable from `out.<slot>` of a part into K's `slots`: not drawn, and no row. kit-refs shows it.
- Removing K leaves its slots as loose cards at their stored positions, until kit-edit. Undo puts the rows back.
- Removing the last membership cable of a slot turns its row into a card at the slot's stored position. The rack has no way to do that; undo and files do.
- Dropping a cable on a row's jack, and pulling a plug out of it, works as on any jack.
- The same hit in two slots: both rows say "Kick"; lists say "Kick (1)" and "Kick (2)".
- 25 slots: five blocks, no crash.
- A long hit name, and all three notes above 100, stay inside their columns.

## Deliverables
One PR, and captures from tools/examples/kit_card_capture.rs, made like face_capture.rs (the real app through `kabl_ui::show`, run with `xvfb-run`, no audio device), with the looks named graphite (dark) and paper (light) as in code_notice_capture.rs:
- 1, 5 and 16 slots, each in graphite and paper, each at zoom 1.0 and 0.58: 12 files, `kit__<slots>__<look>__z<zoom>.png`. The window is large enough to hold the whole card.
- In both looks at zoom 1.0: a card with gate, tap and open cables; a kit with "Vel / Accent" on; a kit with an empty and a missing slot; a loose slot beside a part's card.
- One sheet that puts the 5-slot card beside the mockup.
Labels must not touch or cross each other, a jack or a chip. Look at every file before reporting. Put them in /secondary/Programming/Github/kabl/.claude/tmp/kit-card-captures/, not in git, and give the absolute paths.

One paragraph in docs/decisions.md, "Drum kits inside a piece", that starts "**The kit card.**": slots are rows inside the kit's own geometry, blocks of five, which jacks show when, and what a loose slot is.

## Done means
Tests are in crates/ui/tests/kit_card.rs unless said otherwise. The frame harness is `H` of crates/ui/tests/browser.rs (22-210) cut to what is needed. Hits come from a test library: `drums()` in crates/ui/tests/sound_ref_play.rs shows how to write one, `test_sounds` in browser.rs (about 1657) how to make it the process's user library.

1. For a kit with 5 slots, `rack::layout` has K in `mods` and no slot, K's `slots` holds the five in id order, `get(slot)` finds the row, and moving K by one unit moves every row and jack by it. The kit takes the room of one card, so a module after it starts at its right edge. Test `slots_are_rows_of_their_kit`. Fails on master: `mods` holds six cards.
2. In the running app the same holds: `module:<K>` is recorded and `module:<slot>` is not, `in:<slot>.gate` and `out:<slot>.out` lie inside `module:<K>`, and there is no `in:<K>.slots`. Test `the_app_draws_a_kit_as_one_card`. Fails on master, and fails if `rack_editor::layout` still passes no cables.
3. With 1, 5, 16 and 25 slots, all optional columns on and off: every jack is inside its row, every row inside the card, no two rows overlap, any two jacks of the card are at least 36.4 apart, and the width is a whole number of units. Test `kit_rows_fit_the_card`. Fails if a block or a column is too small.
4. With 1, 5 and 16 slots, long names and three-digit notes, at the zooms 0.5, 0.58, 0.75, 0.77, 0.91, 1.0, 1.5 and 2.0 (`ZOOMS`, crates/ui/tests/geometry.rs:24), in both looks: no two texts painted in the card overlap, none overlaps a jack, and none leaves the card. Read the painted text shapes, not computed ones. At 0.58 the hit's name is painted, at 0.5 no text of a row is. Test `kit_texts_never_overlap`. Fails if a text is not shortened or left out.
5. Of a piece with 3 slots and a tap from one slot, the frame has a cable for the tap and none for the memberships, and the tapped jack's accessibility name says "1 cable", the others "0 cables". Test `membership_cables_are_not_drawn`. Fails on master, where they are drawn and counted.
6. `open` has a jack only in the row with an open note. `velocity` has none until the chip is clicked or a cable ends at it. Clicking the chip leaves the patch unchanged. Test `optional_slot_jacks_show_when_used`. Fails if a cabled jack loses its place.
7. A click on a row selects K, a drag on it moves K and no slot, and neither changes a slot's values. Undo restores the position in one step. Test `a_row_is_part_of_the_card`. Fails if a row takes clicks itself.
8. A selected kit lights a cable at one of its slots, a hovered row only its own slot's cables, and a kit's cable with another module selected is not lit. A helper in kit_card.rs decides it; unit test `a_kit_lights_the_cables_of_its_slots` in that file. `grep -n "kit_card::" crates/ui/src/lib.rs` shows `draw_cables` using it. Fails if only the two ends of the cable are compared.
9. A loose slot is a card with its hit's name and "Not in a kit", and all five jacks. An empty slot in a kit reads "Empty", a missing one "(missing)". A kit without slots says so. Test `loose_empty_and_missing_slots`. Fails on master, where the title is "Kit Slot".
10. The Keys tag is on the kit that has the keyboard, not on one with a slot's `gate` cabled, and not on a part with a cable at `gate.2`. Test `the_keys_tag_follows_the_keyboard`. The last case fails on master. `grep -n "fn uncabled" crates/ui/src/part_card.rs` finds nothing.
11. `cargo +1.100.0 test -p kabl-ui --test kit_card --test geometry --test browser --test accesskit --test sound_ref_play --test module_names --test composite_refs`, `-p kabl-ui --lib --bins`, `cargo check -p kabl-tools --examples`, `cargo fmt --all -- --check` and `.github/scripts/clippy.sh` pass. No existing test is changed.
12. `grep -n "The kit card" docs/decisions.md` finds the paragraph.
13. The captures above exist and were looked at.
