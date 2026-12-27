# Handover, 2026-12-23 22:05: V1 coordinator, development running

Kosta, 12-23 evening: "Continue dev". Read this file, then `docs/STATE.md`. Role: `/nonslop:coordinator`, V1 only (V2 has its own session and the clone `kabl-av`).

## Where things stand
- origin/master is 0a5967e1. Merged 12-23: #451 to #453, #455 to #458, #462, #450 (kits, nested), #448 (rim and snap, both accepted by Kosta for 1.0), #465 (drum hits as presets), #464 (the kit card). Merged 12-24: #469 (seven factory kits), #470 (`--help`), #473 (kit lists), #475 (badge names), #476 (launch commands in the docs).
- PAUSED by Kosta 12-25 ("NO HEAVY WORK", then "Light work is ok"): no builders, builds or renders until he says so. Nothing is running.
- #389 `claude/state-1218`: this branch, merged last.

## Remaining, in order
1. broken-preset is merged (#481 @1bba8c7d), stacked-badge is #483 (Kosta chose B; the builder removes the switch, then verify, delta review, CI, merge); then keys-candidates (briefs in `.claude/tmp/coord1221/`). Build speed: plan in `coord1221/build-speed.md`, needs his go and his OK for a scratch target dir.
2. "raw-names-2" (STATE, In flight): write the brief, dispatch.

Briefs are in `.claude/tmp/coord1221/` of this worktree. Every builder prompt says: no new lint suppressions without Kosta's approval.

## Open for Kosta
The draft post kabl-002 (STATE, Publisher; post nothing without his approval); the look of the kit card and the touch-load defaults (Load sound, Enter and double-click all load and go to the rack; Delay says "no clock"); the older questions in STATE.

## On another machine
- Not in git, copy by hand: `CLAUDE.md`, `.nonslop.toml`, `.cargo/config.toml` (names a target dir on `/secondary`), the coordinator's memory folder, the publisher folder (no remote), and `.claude/tmp/coord1221` and `coord1222` (reports, clips, captures).
- nonslop's slice records are local: register an open slice again with `slice new` before `slice verify`.
- Builder and reviewer sessions do not move. Start fresh ones with the brief, the branch name and the text above.
- Older local leftovers with edits that were never merged: worktrees `agent-a33dc2beb27fc4692` (#206) and `agent-a3a6142dd001405ae` (#316), `.worktrees/state-1127d`, `g4-f-fb`, `living-rack`.
