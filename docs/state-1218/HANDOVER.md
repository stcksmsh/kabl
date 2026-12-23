# Handover, 2026-12-23: V1 coordinator, before a move to another machine

Kosta, 12-23: "Stop soon and checkpoint, need to move machine". Development is stopped; no V1 builder runs. Read this file, then `docs/STATE.md`. Role: `/nonslop:coordinator`, V1 only (V2 has its own session and the clone `kabl-av`).

## Where things stand
- origin/master is a460dd3c (#458). Merged 12-23: #451 to #453 and #455 to #458.
- #450 `claude/kit-nested-ui` @506484e574937c42119c1747c80072203f89cf36: verify ok, CI green, review must-fix, both review rounds used. Waits for Kosta: one more round (recommended), or he merges and a follow-up fixes it.
- #448 `claude/drum-rim-snap-3` @c14e136e89de03813981f60926afe822ffb7b444: verify ok, CI green, no review yet. Waits for Kosta's verdict on the rim and on the snap.
- #462 `claude/factory-paths-notes` @2fbf2efc85d10fa574ea8798623fd181a4a4c346: verify ok, review minor, CI was running at this checkpoint. If still open: merge on green CI.
- #389 `claude/state-1218`: this branch, merged last.

## Remaining, in order
1. On Kosta's yes for #450: a builder does the fix below, merges origin/master in, then verify, a delta review from 506484e5, CI, merge. Its brief is `kit-nested-ui.md` here.
2. After #450: `kit-presets.md` and `kit-card.md` (can run side by side), then `kit-presets-2.md` and `kit-card-2.md`, then the small slice "raw-names-2" (STATE, In flight). The kit-card builder adds its new layout reads to `visible` or the memo key from #456, and drops the brief's workaround facts about `rack_editor::layout`.
3. #448: one voice good: take the other out, then opus review and merge. Both good: review and merge. Still toyish: recommend leaving it out of 1.0.

## The fix for #450
#450 changed `kabl_engine::sound_ref::expands` so that a kit also needs a slot that plays. `crates/kabl-render/src/main.rs:114` (#449) needs master's meaning, so a found kit preset whose hits are all missing is reported as if the preset were missing.
1. `crates/engine/src/sound_ref.rs`: give `expands` back its body and doc comment from origin/master.
2. Put the new meaning (a reference or inline kit that plays something) in a separate public function beside it; use that in `crates/ui/src/control.rs`.
3. Test in `crates/engine/tests/kit.rs`: a part on a kit preset with all hits missing has `expands` true and the new function false; with one hit present both are true; an inline kit without a playing slot is false in the new function. It fails if the two become one function again.
4. Correct sentences in `docs/decisions.md` and the PR body that give `expands` the new meaning.
5. Same commit: the comment at `crates/ui/src/app/audio.rs:347` says the audio runs when a preset fails. At app start `advance_start` (`app/frame.rs:574`) mutes the output until Retry. Correct the comment, not the behaviour.

Do not touch `crates/kabl-render`. Checks: `-p kabl-engine --test kit --test sound_ref`, `-p kabl-ui --lib --test sound_ref_play`, `-p kabl-render`, clippy.sh, fmt.

## Open for Kosta
#450 round; rim and snap; the draft post (STATE, Publisher); touch-load defaults (Load sound, Enter and double-click all load and go to the rack; Delay says "no clock"); the older questions in STATE.

## On another machine
- Not in git, copy by hand: `CLAUDE.md`, `.nonslop.toml`, `.cargo/config.toml` (names a target dir on `/secondary`), the coordinator's memory folder, the publisher folder (no remote), and `.claude/tmp/coord1221` and `coord1222` (reports, clips, captures).
- nonslop's slice records are local: register #448 and #450 again with `slice new` before `slice verify`. The brief for #448 is `drum-rim-snap-3.md` here.
- Builder and reviewer sessions do not move. Start fresh ones with the brief, the branch name and the text above.
- Older local leftovers with edits that were never merged: worktrees `agent-a33dc2beb27fc4692` (#206) and `agent-a3a6142dd001405ae` (#316), `.worktrees/state-1127d`, `g4-f-fb`, `living-rack`.
