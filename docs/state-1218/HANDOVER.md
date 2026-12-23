# Handover, 2026-12-23: V1 coordinator, development stopped

Kosta, 12-23: "Dont continue dev here, kill builders if theyre running now, we want a quieter machine". No V1 builder, build or CI watcher runs. Start nothing until Kosta says to resume. Read this file, then `docs/STATE.md`. Role: `/nonslop:coordinator`, V1 only (V2 has its own session and the clone `kabl-av`).

## Where things stand
- origin/master is bf941cef (#462). Merged 12-23: #451 to #453 and #455 to #458.
- #450 `claude/kit-nested-ui` @d0ddd6597990ce9a3e8870a4e68bdec0429fff15: the last fix round is done, master bf941cef is in, verify ok, review clean (both recorded). CI: 12 of 13 green, `windows` was still running.
- #448 `claude/drum-rim-snap-3` @38d3cc4f8875d0eb91bd8de75d1d55ba9f47044c: a WIP commit, not verified or reviewed. Kosta accepted both sounds as solo tracks; both stay for 1.0. This round fixes his two remarks. Measured: velocity 0.17 is 12.2 dB (rim) and 11.6 dB (snap) below full; snap centre 2194 Hz at tune 1100, 3818 at 2150; default full hits identical to c14e136e, the snap also at tunes above the default.
- #389 `claude/state-1218`: this branch, merged last.

## Remaining, in order
1. #450: `nonslop ci 450 --timeout 7200` (no pipe), merge with the full sha, clean up.
2. After #450: `kit-presets.md` and `kit-card.md` (can run side by side), then `kit-presets-2.md` and `kit-card-2.md`, then the small slice "raw-names-2" (STATE, In flight). The kit-card builder adds its new layout reads to `visible` or the memo key from #456, and drops the brief's workaround facts about `rack_editor::layout`.
3. #448: a builder (brief `drum-rim-snap-3.md` here, the branch and the numbers above) shows that the new tests fail on the old source (c14e136e), merges origin/master in, runs the crate tests, clippy.sh and fmt, and renders `coord1222/rim-snap-3/fixed-solo.wav`, a solo track. Then send Kosta the clip for information, verify, a first opus review, CI, merge.

## Open for Kosta
the draft post kabl-002 (STATE, Publisher; post nothing without his approval); touch-load defaults (Load sound, Enter and double-click all load and go to the rack; Delay says "no clock"); the older questions in STATE.

## On another machine
- Not in git, copy by hand: `CLAUDE.md`, `.nonslop.toml`, `.cargo/config.toml` (names a target dir on `/secondary`), the coordinator's memory folder, the publisher folder (no remote), and `.claude/tmp/coord1221` and `coord1222` (reports, clips, captures).
- nonslop's slice records are local: register #448 and #450 again with `slice new` before `slice verify`. The brief for #448 is `drum-rim-snap-3.md` here.
- Builder and reviewer sessions do not move. Start fresh ones with the brief, the branch name and the text above.
- Older local leftovers with edits that were never merged: worktrees `agent-a33dc2beb27fc4692` (#206) and `agent-a3a6142dd001405ae` (#316), `.worktrees/state-1127d`, `g4-f-fb`, `living-rack`.
