# Kit card, the lists: a kit is one thing outside the rack too

## Task
Background. An inline drum kit is a `kit` module (K) and one `kit.slot` module per drum. A slot belongs to K by a cable from its `out` to K's `slots`, called its membership cable. After kit-card the rack draws K and its slots as one card and does not draw membership cables.

This is split from kit-card because it stands alone and that slice is at its file limit. Four lists outside the rack still show how a kit is stored:

1. The Routing drawer lists every membership cable: "Kick Out → Kit Slots".
2. The Composites window offers every slot as a module of its own, so a kit can be torn apart into two composites.
3. Explain lists K's `slots` inputs and each slot's `out → Kit`.
4. "Why no sound" tells the user to cable the `gate` of a kit or a slot, which plays from the keyboard without one.

## Branch
claude/kit-card-2, from origin/master

## Requires
kit-card (claude/kit-card) merged.

## Scope
In: crates/ui/src/kit_card.rs, crates/ui/src/drawer.rs, crates/ui/src/composites.rs, crates/ui/src/explain.rs, crates/ui/src/inspect.rs, crates/ui/tests/kit_card.rs, docs/decisions.md
Out: the rack and the card (crates/ui/src/rack/**, rack_editor.rs, lib.rs), a kit's own help text and Explain page, editing of slots (kit-edit), crates/engine/**, crates/core/**, patches/**

## Precepts
Neither docs/PRECEPTS.md nor docs/DESIGN.md exists in this repository (checked at 7cee6147 and on origin/master), so there are no ids to name. In their place: docs/decisions.md, "Drum kits in the engine" (3118) and "Drum kits inside a piece" (3132). If either file exists when you start, read it first and report the ids this slice touches.

## Facts
All read at 7cee6147, before kit-card, not run. Line numbers will have moved a little.

- `kabl_engine::sound_ref::members(doc)` (crates/engine/src/kit.rs:95) gives the slots of each kit. The function that tells a membership cable, `membership` (108), is private: a cable from the `out` of a `kit.slot` to the `slots` of a `kit`. crates/engine is out of scope. kit-card needs the same test for the rim and badge of a row's jack; use its helper in kit_card.rs, or put one there.
- crates/ui/src/drawer.rs `lists` (about 363): takes every cable between two jacks, shows the count in "Cables N", records `cable-row:<id>`, and shows "No cables yet..." when there are no cables and no routes.
- crates/ui/src/composites.rs, the Composites window: every module in no composite is a checkbox `composite:select:<id>` (1425-1438). "Encapsulate selection" (1448) calls `encapsulate(editor, members, children, name)` (192), which refuses members owned by another composite and makes a port for each cable that crosses the boundary. The other callers are crates/ui/src/code_examples.rs:255 and a unit test in rack_editor.rs:928.
- crates/ui/src/explain.rs `module` (1381): "Inputs" from every jack cable into the module, "Outputs" from `outgoing` (284) of each output. The signal path (`path_to_output`, 369) runs from a slot over its membership cable to K and to the `out`. That is how the sound goes, and "Kick → Kit → Out" reads right: leave it.
- crates/ui/src/inspect.rs (680-713): `open_gates` names each module on or next to the signal path with an input called `gate` and no cable there. `kit` and `kit.slot` both have one. The line reads "No cable into: ..." (764).
- After kit-card, `names::title_by` names a slot by its hit, so these lists say "Kick", not "Kit Slot".
- PR #437 and kit-nested-ui both changed composites.rs near `compile` and `commit`; this slice does not touch those.

## Constraints
- A membership cable is not in the Routing list and not in its count. With only membership cables, the drawer says "No cables yet...". A tap from a slot's `out` to anything else is listed as before.
- The Composites window lists a kit, not its slots. A loose slot, in no kit, is listed as before.
- `encapsulate` takes the slots of every selected kit along, whoever calls it, before it looks at what crosses the boundary. So no membership cable becomes a port. When such a slot is already in another composite, it is refused with the message there is.
- `encapsulate_with`, for patch generators, stays as it is.
- Explain leaves membership cables out of "Inputs" and "Outputs". A section with nothing left is not shown.
- `open_gates` skips `kit` and `kit.slot`.
- A document without kits shows the same lists as before.
- No new dependency. Existing golden renders untouched.
- Cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4` (if that says heavy is unknown, call /home/stcksmsh/.claude/plugins/cache/nonslop/nonslop/0.2.114/cli/nonslop instead). Never set CARGO_TARGET_DIR, never cargo clean. Run tests per target. Send long output to a file and read its end.
- Every checkout has its own build folder (kabl-target/checkouts/<hash>). Build only the targets you need, and never delete another checkout's folder.
- `git commit -s`, every commit with a body that says why and a blank line before Signed-off-by. No Claude attribution and no session link. Set the PR body with `gh api`. Never `git add -A`, never force-push, never merge.
- Write nothing under /home or /tmp. Scratch goes in /secondary/Programming/Github/kabl/.claude/tmp/kit-card-2/, deleted at the end. Run tests that use temporary folders with TMPDIR set to that folder.
- No audio playback, offline renders only. Do not start the app on the default output.

## Edges
- A slot cabled to two kits: both cables are membership cables and neither is listed. Encapsulating the kit with the higher id does not take the slot along, as `members` puts it in the other one; its cable then becomes a port, as it does today.
- A file in which a kit and its slots are in different composites already: it opens as it is, nothing is moved.
- A cable from `out.<slot>` of a part to K's `slots` stays in the Routing list. It is the only place that shows it.
- Undo of an encapsulation frees the kit and its slots in one step.

## Deliverables
One PR, no captures. One sentence at the end of the paragraph "**The kit card.**" in docs/decisions.md: the lists treat a kit as one thing, and a composite takes a kit with its slots.

## Done means
Tests are in crates/ui/tests/kit_card.rs and use the kit of 3 slots that kit-card's tests have.

1. With a tap from one slot and the kit's `out` cabled, the Routing drawer records a `cable-row:` for those two cables, none for the three memberships, and paints "Cables 2". Without those two cables it paints "No cables yet". Test `the_cable_list_leaves_out_kit_membership`. Fails on master, which lists five.
2. The Composites window has `composite:select:<K>` and none for a slot in a kit, and has one for a loose slot. Test `a_kit_is_one_entry_in_the_composites_window`. Fails on master.
3. `encapsulate` of only K makes a composite whose members are K and its slots, with one port, for the kit's `out`. One undo takes it back. Test `a_composite_takes_a_kit_with_its_slots`. Fails on master, where K is the only member and `slots` becomes a port.
4. Explain of K paints no line with "slots", and Explain of a slot without a tap paints no "Outputs"; with a tap it paints the tap only. Test `explain_leaves_out_kit_membership`. Fails on master.
5. "Why no sound" for an uncabled kit, and for one of its slots, has no "No cable into" line; for an `env.adsr` with an open gate on the same path it still has one. Test `an_uncabled_kit_is_not_an_open_gate`; `diagnosis_lines` in crates/ui/tests/module_names.rs (37) shows how to read the lines. Fails on master.
6. `cargo +1.100.0 test -p kabl-ui --test kit_card --test drawer --test composites --test explain --test signal_inspection --test module_names`, `-p kabl-ui --lib --bins`, `cargo fmt --all -- --check` and `.github/scripts/clippy.sh` pass. No existing test is changed.
7. `grep -n "takes a kit with its slots" docs/decisions.md` finds the sentence.
