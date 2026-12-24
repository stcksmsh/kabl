# Handover, 2026-12-23 22:05: V1 coordinator, development running

Kosta, 12-23 evening: "Continue dev". Read this file, then `docs/STATE.md`. Role: `/nonslop:coordinator`, V1 only (V2 has its own session and the clone `kabl-av`).

## Where things stand
- origin/master is 60517499. Merged 12-23: #451 to #453, #455 to #458, #462, #450 (kits, nested), #448 (rim and snap, both accepted by Kosta for 1.0), #465 (drum hits as presets), #464 (the kit card).
- `claude/kit-presets-2`, PR #469 @cad8c289: first review must-fix (peak rule over repeated strikes, truthful texts, own linker for previews); a builder is at work on it.
- `claude/help-flag`: a builder is at work on it.
- #389 `claude/state-1218`: this branch, merged last.

## Remaining, in order
1. `claude/kit-presets-2`: receive the builder, `slice verify`, review, `nonslop ci <n> --timeout 7200` (no pipe), merge with the full sha, clean up. Send Kosta its solo clip per kit.
2. `claude/help-flag` (approved by Kosta 12-23): the same steps.
3. `kit-card-2.md`: facts checked at 77b160f7; register and dispatch.
4. "raw-names-2" (STATE, In flight): write the brief, dispatch.

Briefs are in `.claude/tmp/coord1221/` of this worktree. Every builder prompt says: no new lint suppressions without Kosta's approval.

## Open for Kosta
The draft post kabl-002 (STATE, Publisher; post nothing without his approval); the look of the kit card and the touch-load defaults (Load sound, Enter and double-click all load and go to the rack; Delay says "no clock"); the older questions in STATE.

## On another machine
- Not in git, copy by hand: `CLAUDE.md`, `.nonslop.toml`, `.cargo/config.toml` (names a target dir on `/secondary`), the coordinator's memory folder, the publisher folder (no remote), and `.claude/tmp/coord1221` and `coord1222` (reports, clips, captures).
- nonslop's slice records are local: register an open slice again with `slice new` before `slice verify`.
- Builder and reviewer sessions do not move. Start fresh ones with the brief, the branch name and the text above.
- Older local leftovers with edits that were never merged: worktrees `agent-a33dc2beb27fc4692` (#206) and `agent-a3a6142dd001405ae` (#316), `.worktrees/state-1127d`, `g4-f-fb`, `living-rack`.
