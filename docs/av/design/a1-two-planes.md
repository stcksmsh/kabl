# A1: the patch with two planes

Design note for slice S7, "picture-nodes". Written 2026-12-26 by reading only: no build, test or program was run. Code read at `claude/av-main` 934dcd64 and `master` 353ea98f.

**DECIDED** is the owner's. **FACT** is what the code shows. **PROPOSAL** is the rest. Paths are under `crates/`.

## Short answer (PROPOSAL)
- Picture modules and wires live in the same tables as sound modules, with the same operations. No new `Op`.
- The name decides the plane. A picture kind starts with `picture.`; a picture socket on a pillar (Shape, Output) does too.
- Picture kinds are described in a second table. `info_for` answers `None` for them, so a forgotten place skips the module or fails to compile.
- `sound_part(patch)` lives in `kabl-core`. It is called inside the compiler and inside the live comparison, not by the callers.
- `pos` stays the one position. A pillar gets one extra stored height, `face.picture_y`.
- Files that use a V2 module get format number **100**, not 13.
- The stored yes or no stays. When its Output is deleted, it moves to another module.

## 1. How a picture module and its wires live in the patch

**FACT**
- `PatchState` has one table of modules (kind, position, params) and one of cables (`core/src/state.rs:12-65`). Kinds and sockets are plain text (`core/src/op.rs:76-89`).
- New `Op` variants need an entry in `docs/decisions.md` (`op.rs:54-55`). An older build cannot read an unknown one.
- The inverse of removing a module restores its params, labels, cables and boxes (`state.rs:107-141`). A `Group` is one undo step (`state.rs:187-196`).
- New ids come from one counter over the whole log, undone entries included (`ui/src/editor.rs:184-212`).
- `compare::diff` copes with any kind (`ui/src/compare.rs:88-274`).

| Option | For | Against |
|---|---|---|
| **Same tables** | Undo, save, compare and ids work today | Every loop over modules sees picture modules |
| Own tables, new operations | Sound code cannot see them | New `Op` variants, second inverse logic, second id space, large shared diff |

**PROPOSAL: same tables.** `AddModule`, `RemoveModule`, `Connect`, `Disconnect`, `SetParam`, `UnsetParam`, `MoveModule`, `SetLabel` and `Group` are used unchanged.

The naming rule is one small file, `core/src/planes.rs`:
- `is_picture_kind(kind)`: starts with `picture.`
- `is_picture_socket(port)`: starts with `picture.`
- A cable belongs to the picture if either end is a picture module or a picture socket.

`kabl-modules` does not depend on `kabl-core` (FACT, its `Cargo.toml`), so the prefix stands there once more. A test keeps the two equal.

**A trap.** FACT: a new copy of a box is placed below the lowest `pos.y` of all modules (`ui/src/composites.rs:716-727`). A low Field would push it down on Sound, so that line must count sound modules only.

## 2. Where picture kinds are described

**PROPOSAL.** New file `modules/src/picture.rs`: a table with kind, name, one-line help, sockets, params (the existing `ParamInfo`) and size. It also holds the extra sockets of the pillars `shape` and `out`. `registry.rs` changes only to put Shape in the Add list.

FACT: adding ports to `SHAPE_INFO` or `OUT_INFO` would show them as jacks on the rack, because `rack/mod.rs:627-649` draws every port of the info.

### Every place that asks, and what it does with a picture kind

| Place | With `None` today (FACT) | Must do (PROPOSAL) |
|---|---|---|
| `engine/src/compile.rs:1011` | Error `UnknownKind` | Keep. This is the alarm |
| `compile.rs:3526` box interfaces | Error | Keep; grouping refuses first (section 8) |
| `engine/src/runtime.rs:169` | `None`, so a full recompile | Never reached after `sound_part` |
| `engine/src/sound_ref.rs:215`, `:243`, `:578` | Unknown socket counts as audio; marked module refused; route dropped | Never reached, the Sound is stripped first |
| **`standalone/src/code_load.rs:109`** | **Registers a stand-in; after that `info_for` answers** | **Must skip picture kinds** |
| `modules/src/code/mod.rs:165` | Refuses only built-in names | Refuse `picture.*` for code modules too |
| `kabl-render/src/lib.rs:621` | Control skipped | Nothing |
| `clap/src/automation.rs:143, 388, 432, 669, 685` | No automation target | Nothing |
| `clap/src/sound_state.rs:171` | Not a built-in, no lane | Nothing |
| `ui/src/names.rs:182`, **`:200`** | Raw key; "Unknown module" | **`:200` asks the second table** |
| **`ui/src/drawer.rs:210`** | "?" | **Ask the second table** |
| `ui/src/lib.rs:2911` drawer page | "Unknown module kind." | S7: name and one line. S8: knobs |
| `lib.rs:909, 5767, 6421, 6509, 6650, 6669, 6898, 7393` | Skipped, raw name or "?" | Nothing: rack jacks, knobs and faces only |
| `ui/src/rack/mod.rs:462` | Not placed on the rack | Nothing. This keeps Field off Sound |
| `ui/src/rack_editor.rs:206, 558, 1005` | Memo key, returns | Nothing |
| `ui/src/composites.rs:254, 392, 1184, 1494` | Skipped | Nothing |
| `ui/src/design_page.rs:1973`, `panels.rs:352, 683, 756` | Skipped or "Missing module" | Nothing: boxes hold no picture modules |
| `ui/src/displays.rs:231, 320` | No live value | Nothing |
| `ui/src/explain.rs:232, 350, 1382`, `drawer.rs:496` | Nothing found; `:1382` says it left the patch | Do not offer Explain on Picture in S7 |
| `ui/src/inspect.rs:205, 283, 697, 964, 983, 1003, 1129` | Skipped | Nothing: "Why no sound?" ignores Field |
| `ui/src/perform.rs:64, 153, 363, 473, 1184, 1244` | No pins, no MIDI | Nothing in S7; stage E |
| `ui/src/perform_view.rs:427, 1560, 1571` | Short name "?" | Nothing in S7 |
| `ui/src/routing.rs:83, 995, 1804, 1859, 2105, 2400` | No source, no row | Nothing |
| `ui/src/editor.rs:571` | Returns | Nothing |

- Fixed built-in kinds, never a picture kind: `first_run.rs:184`, `kit_card.rs:158`, `perform_view.rs:990, 2125`, `seq_editor.rs:7`, `code_examples.rs:171`.
- **Lists of kinds.** `KNOWN_KINDS` and `ALL_INFOS` (`registry.rs:60, 209`) feed the Add list (`lib.rs:2174`), the default kind (`lib.rs:619`) and `editor.rs:710`. Shape joins both lists, at the end. Picture kinds do not.
- **Tests.** About ten loop over these lists, so Shape will meet them: `help.rs:722`, `ui/tests/geometry.rs:739`, `face_width.rs:47`, `cable_stubs.rs:363`. `modules/tests/shape.rs:249-250` says Shape is not listed and must turn round.
- **Two lists show every module or cable without asking `info_for`.** The box tool would offer Field (`composites.rs:1426`); hide it. The drawer's cable list names both ends (`drawer.rs:241-278`); with the right names, showing `Field Picture > Output Picture` is fine.
- The Add list prints raw kinds (`lib.rs:2185`). Picture entries show their name, `Field`.

## 3. How the sound side never sees them

**FACT**
- An unknown kind stops the compile (`compile.rs:1011`). A different module count asks for a recompile (`runtime.rs:155`).
- All compiles end in `compile_inner` (`compile.rs:1891`): `compile`, `compile_scoped`, `compile_per_voice`, `PatchEngine::new_scoped` and `build_swap_scoped` (`patch_engine.rs:286, 577`).
- `Delivery::expanded` returns the document untouched when it holds no Sound or kit (`control.rs:270-279`).

| Option | A forgotten call |
|---|---|
| Each caller strips the patch | Possible in more than ten places |
| Only in `Delivery::expanded` (as in BUILD-PLAN) | Misses the plugin's check, the renderer, previews and file check |
| **Inside the engine's two doors** | No caller can forget |

**PROPOSAL.** `sound_part(&PatchState) -> Cow<PatchState>`. Without picture parts it borrows and copies nothing. Otherwise it applies the ordinary `Disconnect` and `RemoveModule` to a copy, so boxes stay valid. It is called in exactly three places:
1. The first line of `compile_inner`.
2. The first lines of `runtime_changes`, on both states.
3. `Linked::new` (`core/src/sound_ref.rs:184`), for a piece used as a part. The content hash stays that of the whole piece.

| Way in | Reaches the doors through |
|---|---|
| App start | `without_presets`, then `PatchEngine::new` (`app/audio.rs:357-358`) |
| Live edit, undo, knob | `Delivery::sync_skipping` (`control.rs:226, 260`) |
| Background compile | `compile_scoped` (`control.rs:365`) |
| Snapshots | `runtime_changes` (`snapshots.rs:103`, `kabl-render/src/lib.rs:699`) |
| Opening a file | `library.rs:470` |
| Plugin load, recall, edit | `clap/src/lib.rs:304, 516` |
| `kabl-render` | `kabl-render/src/lib.rs:753` |
| Previews, first-run render | `sound_preview.rs:213`, `first_run.rs:272` |
| Boxes, "Why no sound?" | `composites.rs:108`, `inspect.rs:558` |
| Standalone self-test | `standalone/src/main.rs:109` |
| `cargo-kabl` | Not needed: it checks code modules and never compiles a patch |

**What makes a missed call loud**
- `info_for` stays `None` for picture kinds, so a compile without `sound_part` returns `UnknownKind`.
- The stand-in hole must be closed (`code_load.rs:109`). Otherwise the first load registers a stand-in for Field, and a missed call then compiles without a word.
- One table test runs each way in above with a piece, and with the same piece plus Field and its wire. Blocks must be equal bit by bit.
- One test on `Delivery`: `Add picture`, undo and redo each give `Outcome::Nothing`, and `counts.graphs` does not change.

**One known exception.** While a compile runs, any edit asks for another (`control.rs:225`). An `Add picture` in that moment causes one extra crossfade between equal graphs. Accept it.

## 4. Heights and places

**FACT.** The Picture side takes a Shape's place from the rack's layout: its column and its row (`ui/src/planes/mod.rs:485-502`). `face.*` params never rebuild the sound (`rack/mod.rs:115`, `editor.rs:717-734`). They are part of the rack's layout key (`rack_editor.rs:128-140`).

| Option for a pillar's height | Verdict |
|---|---|
| **`face.picture_y` on the module** | Undo, save and compare work today |
| Third number in `Vec2`, or a new operation | Changes the format of every file |
| A label | Text, not a number |

**PROPOSAL**
- Pillar: `pos` is column and Sound row, as today. `face.picture_y` is the height on Picture. If absent, it follows the rack row, as now.
- Picture node: `pos` holds both. `x` uses the rack's units, so columns match. `y` is the height on Picture.
- A drag writes once, on release. Up or down: `set_presentation`. A node, or a pillar's column: `MoveModule`. Both at once: one `Group`.
- In S7 a sideways drag moves only the thing in the hand. Making room is S11.
- Two places clear `face.*` and spare only `face.picture_side` (`lib.rs:4324`, `rack_editor.rs:1013`). Both must spare everything that starts with `face.picture_`.
- **Older builds.** FACT: they keep an unknown `face.*` value, but "Edit face" and "Reset face" drop it. With number 100 they do not open such a file at all.

## 5. The file

**FACT**
- The number is 12 on both lines. `schema_for` picks the lowest that fits, looking at every entry and its inverse (`core/src/format.rs:36-84`). `check_schema` accepts everything from 8 to the current number (`:154-166`).
- There is no `v1.0.0` tag yet. The newest is `v1.0.0-rc.2`, which reads only number 8.
- V1 does not raise the number for a new sound kind (`docs/decisions.md`, 2026-10-11).
- A piece with Shape is saved as 8 today, if nothing else in it needs more.

**What happens today without a new number (FACT, from reading):**

| Program | Piece with Shape or an unwired Field | Field wired into Output |
|---|---|---|
| rc.2 and V1's master | **Opens. The module becomes a stand-in** | "the patch doesn't build: ...", as `out` has no such socket |
| Plugin, from a DAW project | Opens the same way (`clap/src/lib.rs:463`); no patch number is checked | Load fails |

The stand-in passes its first audio input to its first output, and treats every used socket as audio (`standin.rs:7`, `code_load.rs:141-170`). For Shape in the ready piece that is the pitch signal, sent into the sound path. So the number is needed for Shape as well.

**PROPOSAL: number 100.**
- Why not 13: the check is a range. If V1 leaves 13 to us and moves to 14, V1 accepts 13 again and opens our files with stand-ins.
- V2 accepts 8 to V1's number, and 100. V1 needs to agree on nothing except to stay below 100.
- 100 is written when an entry adds `shape` or a `picture.*` kind, or connects a picture socket. The yes or no alone does not raise it.
- When a sync brings a new V1 number, V2 goes to 101.
- FACT: existing tests that refuse 99 and 200 stay valid (`older_schema.rs:45`, `kabl_format.rs:172`).
- As with number 12, a piece keeps 100 after `Remove picture`, because its history holds the modules.

**With 100:** rc.2, V1's master and their plugins refuse the file. The text is poor: "can't read the patch: UnknownSchemaVersion(100)" (`library.rs:231, 452`). V1 could say this before 1.0 ships: "This piece was made with a newer kabl." It is a small change on V1's side.

**Two more formats need the same rule.** The plugin's project state has its own number, 5 or 6 (`clap/src/lib.rs:647, 674`; `sound_state.rs:125-133`). A box package has 1 to 4 (`composites.rs:573, 613`). Both write 100 when they hold a V2 module, and V2 accepts it.

## 6. Output, Field and Shape

**PROPOSAL.** One type of picture socket for now, "picture". Nothing can be wired wrongly, and Output accepts Shape's line directly.

| Thing | Stored socket | The user reads | Settings |
|---|---|---|---|
| Field, `picture.field` | out: `out` | `Picture` | `Brightness`, `Size`, `Speed`, each 0 to 1 |
| Output, `out` | in: `picture.in` | `Picture` | None new |
| Shape, `shape` | out: `picture.out` | `Line` | None new |

- Field's settings stand in the table from S7, so S8 needs no format change. Their knobs appear in S8, when they do something.
- S7 draws Field's wire and Shape's and Output's sockets. Making wires by hand is S8.
- An Output with nothing plugged in says "Nothing plugged in".
- With several Outputs in a piece, the picture Output is the one that holds the stored yes, else the lowest id. FACT: `set_picture_side` takes the lowest id today (`planes/mod.rs:50-55`).
- FACT: the picture window opens with the stored yes (`app/av.rs:84-86`) and draws only Shape. In a piece without Shape it would be black.
- PROPOSAL: until S8 it does not open without a Shape, and Output says "The picture window shows Field from the next build."

## 7. Undo and one history

**FACT.** The yes or no is `face.picture_side` on an Output (`planes/mod.rs:18-62`), so it goes when that Output is deleted. If the picture side goes while Picture is in front, the view returns to the rack (`planes/mod.rs:166-174`).

**Keep the stored value?** Yes. A side with no modules must stay (DECIDED), and presence cannot say that. Adding a picture module always stores the yes in the same step.

**PROPOSAL, each one `Group`, one undo:**
- **`Add picture`**: store the yes on Output, add Field to the left of Output at a free height, connect Field to Output. Without an Output, put one in too.
- **Picking `Field` in a sound-only piece**: the same step (DECIDED).
- **Adding a picture module later**: it wires itself to Output if Output's `Picture` is free.
- **`Remove picture`**: remove all `picture.*` modules, cut wires at picture sockets, clear all `face.picture_*`. The rest of the piece is as before.
- **Deleting Output**: the step also moves the yes to another Output, else to the module with the lowest id. The place is `PatchEditor::append` (`editor.rs:257-281`), which already adds clean-up to each removal. `has_picture_side` then reads any module, not only `out`.
- **Without an Output** the switch stays, and Picture says "This piece has no Output. Add one to hear it and see it." The next Output added takes the yes back.
- **The last picture module goes**: a quiet line, "The picture side is empty. `Remove picture`". No dialog.

The history stays one list. If undo changes the side you do not see, a note says so: "Undone on Picture: moved Field".

## 8. Boxes, presets, copies, lessons, drawer

| Case | S7 does | Words |
|---|---|---|
| Group a picture module | Not offered | |
| Group a Shape or Output that has a picture wire | Refuse. FACT: the crossing wire would become a box port the engine does not know (`composites.rs:234`, `compile.rs:3526`) | "Shape has a wire on the Picture side. Unplug it there first." |
| Shape inside a closed box | As today: not on Picture (FACT, tested in `two_sides.rs:1385`) | |
| Add Field while a box is open | Goes to the piece itself, and the view turns to Picture | "Field was added to the piece, not to this box." |
| A piece with a picture used as a part | Plays its sound; its picture is left out | On the part: "Its picture shows only when you open the piece itself." |
| Save to the library, previews | Work through section 3 | |
| Copy between pieces | FACT: I found only box packages. They hold no picture modules | |
| Restore in Compare | Works, one undo | |
| Lessons | Nothing new; no lesson uses the picture yet | |
| Drawer with Field selected | Name, one line of help, `Remove` | "Slow colour clouds. The ground everything stands on." |
| Plugin | Plays the sound half, no switch, no button | DECIDED: "The picture needs the kabl app" |

The plugin counts picture modules towards its limit of 128 modules (`sound_state.rs:187`). Leave it.

## 9. Slices

Take in master first; it is four commits ahead.

| Slice | You can | Files (at most 12) | Done means |
|---|---|---|---|
| **S7a shape-listed** | Add Shape from the Add list | `core`: `planes.rs` (new), `lib.rs`, `format.rs`, one test. `modules`: `registry.rs`, `code/mod.rs`, `tests/shape.rs`. `ui`: `help.rs`, `composites.rs`. `clap`: `lib.rs`, `sound_state.rs` | Shape is added, saved, loaded; file, project state and box package say 100; a plain piece still says 8 |
| **S7b add-picture** | Press `Add picture` and see Field wired into Output on Picture | `core`: `planes.rs`, `sound_ref.rs`. `engine`: `compile.rs`, `runtime.rs`, one test. `modules`: `picture.rs` (new), `lib.rs`. `standalone/code_load.rs`. `ui`: `planes/mod.rs`, `lib.rs`, `app/av.rs`, one test | One undo step; no compile; sound equal bit by bit on every way in; save and load give the same piece |
| **S7c picture-places** | Move Field, Output and Shape on Picture | `ui`: `planes/nodes.rs` (new), `planes/mod.rs`, `lib.rs`, `rack_editor.rs`, `names.rs`, `drawer.rs`, `composites.rs`, one test | Each drag is one undo; heights survive save, load and "Reset face"; the Sound rows do not move |
| **S7d picture-off** | Pick `Field` from the list, delete things, `Remove picture` | `ui`: `planes/mod.rs`, `planes/nodes.rs`, `lib.rs`, `editor.rs`, `browser.rs`, `composites.rs`, two tests. `clap`: one test | The yes survives deleting Output; `Remove picture` and its undo restore exactly; refusals and the plugin line show their words |

Order: a, b, c, d. S7b is full; if it grows, `app/av.rs` moves to S7c.

**Collisions with V1.** FACT, the last 15 commits on master:

| File | Commits | Slices |
|---|---|---|
| `ui/src/lib.rs` | 6 (#456, #457, #458, #464, #475, #478) | b, c, d |
| `ui/src/composites.rs` | 3 (#450, #457, #473) | a, c, d |
| `ui/src/rack_editor.rs` | 3 (#456, #464, #469) | c |
| `ui/src/names.rs`, `browser.rs` | 2 each | c, d |
| `ui/src/help.rs`, `drawer.rs`, `clap/src/lib.rs` | 1 each | a, c |
| `registry.rs`, `format.rs`, `compile.rs`, `runtime.rs`, `editor.rs`, `code_load.rs`, `core/src/sound_ref.rs` | 0 | a, b, d |

- In `lib.rs` add only calls into `planes`: the button beside the switch (`:2257`), the Add list (`:2174`), the reset filter (`:4324`).
- `registry.rs` had 9 commits on master since 12-15, for the drums. Put Shape's lines at the end.

## 10. The three biggest risks

| Risk | First test to write |
|---|---|
| **A picture module reaches the sound without a word**, because a stand-in hides the missing `sound_part` | Load a piece with Field through `stand_in_missing_in`, then assert that `info_for_in` with the returned scope still gives `None` for `picture.field` |
| **`Add picture` makes the sound flicker**, through a compile nobody expected | On a held note: `Add picture`, move, undo, redo. Every `Delivery` outcome is `Nothing`, and each block equals the run without them |
| **A V1 program opens a V2 piece and damages it or plays noise** | Save a piece with only Shape and one with Field. Both headers say 100, and a check with V1's range, 8 to 12, refuses both |

## Not checked
- How the ten tests over all kinds react to Shape in the list. S7a finds out.
- How loud Shape's stand-in is in V1. Read, not heard.
- The cost of `sound_part` on a very large piece. It copies the patch twice per edit, on the control thread, and only in pieces with a picture.

## Questions for the owner
1. May V1 get one small change before 1.0, so that it says "This piece was made with a newer kabl" instead of an error code? *Recommendation: yes; after the release it is too late for those users.*
2. Until the next slice draws Field, may the picture window stay closed in a piece without a Shape, instead of opening black? *Recommendation: yes.*
3. When you delete Output, should the picture side stay, with a line that says an Output is missing? *Recommendation: yes, because only `Remove picture` should take it away.*
