# shape-listed: Shape can be added by hand, and its pieces say they are V2's

## Task
Shape is the first instrument of kabl V2. Today it exists only in ready-made pieces: the Add list does not have it. This slice puts it in the list, so that the owner can build with it. A piece that holds a Shape must not open in a kabl that does not know it: today V1 opens such a piece, puts a stand-in in place of Shape and sends its pitch signal into the sound path. So files with a Shape get a format number that V1 refuses.

It is slice S7a of `docs/av/design/a1-two-planes.md` (read sections 1, 2 and 5).

## Branch
claude/shape-listed, from origin/claude/av-main

## Requires
The master sync `av-sync/2026-12-26` merged into `claude/av-main`.

## Scope
In: crates/core/src/planes.rs, crates/core/src/lib.rs, crates/core/src/format.rs, crates/core/tests/planes.rs, crates/modules/src/registry.rs, crates/modules/src/code/mod.rs, crates/modules/tests/shape.rs, crates/ui/src/help.rs, crates/ui/src/composites.rs, crates/clap/src/lib.rs, crates/clap/src/sound_state.rs, crates/ui/tests/shape_listed.rs
Out: everything with a picture (`Add picture`, Field, wires on Picture: S7b to S7d); `crates/engine/**`; `crates/visual/**`; the sound of Shape; `docs/**`; `patches/**`. A test elsewhere that loops over all kinds and fails because of Shape: say which and why, and ask before you touch it.

## Facts
Read on 2026-12-26 at 934dcd64; the design note has the places. Check lines before you rely on them.
- `KNOWN_KINDS` and `ALL_INFOS` (`crates/modules/src/registry.rs`:60, 209) feed the Add list. Shape's info is found outside them today. `crates/modules/tests/shape.rs`:249 asserts that it is not listed.
- `schema_for` picks the lowest number a log needs, over every entry and its inverse; `check_schema` accepts the range 8 to 12 (`crates/core/src/format.rs`:36-84, 154-166).
- The plugin's project state has a number of its own, 5 or 6 (`crates/clap/src/lib.rs`:647, 674; `sound_state.rs`:125). A box package has 1 to 4 (`crates/ui/src/composites.rs`:573, 613).
- About ten tests loop over all listed kinds (help text, face geometry, widths, stubs); Shape will meet them.

## Constraints
- Decided by the coordinator: the number is 100, for the piece, for the plugin's state and for a box package, whenever one of them holds a `shape` or a kind that starts with `picture.`, or a wire at a socket that starts with `picture.`. V2 reads V1's range and 100, and nothing between. A piece without any of these is written exactly as before, byte for byte.
- The naming rule (`picture.` for kinds and sockets) stands once in `crates/core/src/planes.rs` and once in `crates/modules`, with a test that keeps them equal. Code modules may not take a name that starts with `picture.` or is `shape`.
- Shape stands at the end of both lists; its group, name and one line of help are in the user's words, as the other oscillators have them.
- The refusal text for a number that is too new says in plain words that the piece was made with a newer kabl.
- No new `Op`, no new dependency. The repository is public: no home paths, e-mail addresses or private links in committed text.

## Edges
- A Shape added and removed again: the history still holds it, so the number stays 100. Say so in the PR.
- An existing piece with a Shape that was saved as 8 (the ready piece): opens, and is saved as 100 the next time.
- Autosave, recovery after a crash, "Save as", a library entry, a plugin project saved and loaded again.
- A Shape inside a box, and the box's package.

## Deliverables
- PR to `claude/av-main`, with a capture of the Add list with Shape and of a small patch built by hand with it, in scratch, paths in the report.

## Done means
1. A user can add Shape from the list, wire it and hear it: a UI test picks it by name, wires it and fails if no `shape` stands in the patch or the engine does not play it.
2. Files: tests fail if a piece with a Shape is not written as 100, if a plain piece is written differently from before, if 100 is refused by V2, or if anything between V1's highest and 100 is accepted.
3. V1 refuses it: a test with V1's range, 8 to 12, refuses 100, and the message names a newer kabl.
4. The plugin's state and a box package follow the same rule, each with a test.
5. The rule for names has its two tests: equal in both crates, and refused for code modules.
6. All tests that loop over the listed kinds pass with Shape among them.
7. Nothing else moved: `cargo test -p kabl-core -p kabl-modules -p kabl-clap`, `cargo test -p kabl-ui`, `cargo test -p kabl-engine --test golden_renders --test shape` pass; clippy with `-D warnings` is clean for the workspace.
