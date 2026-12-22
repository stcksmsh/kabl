# kabl AV M1: revision after the owner's V2 decision

This revises the plan I already delivered. Apply the edits in section 3 to the three briefs; everything not named here stands. Read-only as before: nothing was edited, built or run. The nonslop facts come from reading version 0.2.108 of its scripts. An older 0.2.24 is also cached, and I did not confirm which one each session loads.

**Two corrections to my first report**
- I called a red `licenses` job "expected". It can't be: the merge guard refuses any failing check. av-visual now regenerates the notices.
- I said the Windows jobs would go red. The main Windows job builds only `kabl-ui`, `kabl-clap` and `kabl-standalone`, so the unix-only clock function should not affect it.

## 1. The V2 branch

**Name: `claude/av-main`**, replacing `claude/av-m1`. It is long-lived, starts from origin/master, and is the base of every AV slice and PR. Nothing goes from it to master until the owner says so.

### Checks that assume master

| Check | What happens to an AV slice | Handling |
|---|---|---|
| `slice verify`, scope (`slice_cli.py:221-269`) and the finish check (`done_check.py:166-183`) | The diff is taken from the merge base with the default branch. Once AV work has landed, a later slice "changes" all of it and fails as out of scope. | Separate clone (below) |
| `slice verify`, "contains the current default" (`:222`); slop and commit checks (`:255-283`) | Compared with master | Separate clone |
| Merge guard, "behind" (`guard.py:2293`) | Uses **GitHub's** default branch. A slice cannot merge unless it contains master's current tip. The clone does not change this. | Sync before each AV merge |
| Merge guard, CI (`guard.py:2308`) | **False green.** `ci.yml` runs only for PRs to master, but `strip-attribution.yml` runs on every PR. Its pass alone satisfies "at least one check passed". | Add `claude/av-main` to `ci.yml` |
| `[slice] max_in_flight` (`slice_cli.py:71,124`) | Defaults to 1, is not set in `.nonslop.toml`, and `--force` does not lift it. The second parallel slice is refused. | Owner sets 2 |
| `nonslop status` in the V1 checkout | Shows `claude/av-main` as "no PR: open the pull request" | V1 coordinator ignores it |

### Set-up, once, before dispatch
1. Coordinator: create and push `claude/av-main` from origin/master.
2. Coordinator: on that branch only, change both `branches: [master]` lines in `.github/workflows/ci.yml` to `[master, claude/av-main]`. Master is untouched.
3. **Owner:** in `.nonslop.toml` on that branch, set `[slice] max_in_flight = 2` and give `[state] file` its own path, for example `docs/av-audit/STATE.md`. The file says only the owner may edit it.
4. Coordinator: make a separate clone, for example `/secondary/Programming/Github/kabl-av`, and run `git remote set-head origin claude/av-main` there.
   - nonslop reads the default branch from that ref, so the first two rows of the table then compare with the AV branch.
   - It cannot be done in the existing repo: all worktrees share the ref, so it would change V1's checks.
   - Subagents are refused this command, so a cloud container needs it in its set-up script.
   - It redefines what the gates compare against, so get the owner's agreement first.

Without the clone, each later slice would have to list all earlier AV files in its scope. That defeats the scope check.

### Taking in master
- **When:** just before each AV slice merges, because the guard demands it; also before the soak, and otherwise about weekly.
- **How:**
  1. Branch `av-sync/<date>` from `origin/claude/av-main`.
  2. Run `git merge origin/master` and open a PR to `claude/av-main`.
  3. Merge it with a **merge commit, never squash**. Recent master PRs were squashed; a squashed sync loses master's ancestry and the "behind" check would never pass.
  4. The open slice then merges `origin/claude/av-main` and is verified and reviewed at its new head.
- **Why that name:** the guard treats branches outside `claude/` as non-slices and asks only for CI. A `claude/` name would fail the scope check on all of V1's changes. If the sync had conflicts, have a reviewer read the resolution.
- **Likely conflicts:** `Cargo.lock`, `THIRD-PARTY-NOTICES.md` (regenerate it), `compile.rs`, `patch_engine.rs`, `audio.rs`, `callback.rs`. For `golden_renders.txt` take master's version.
- **Weak point:** if V1 merges while an AV PR's CI runs, the AV PR is behind again. For M1, hold V1 merges during that window. The lasting fix is for nonslop to compare with the PR's own base; that is the owner's tool and decision.

## 2. Neutral to the three UI concepts

I have not seen the mock-ups. I judged against the stated direction: audio rack, Blender-style video graph, shared signals and nodes.

**Changed to stay neutral**
- A telemetry source is now identified by **module id plus output port**, which any concept can address. `Role` is only a drawing hint.
- The list of tapped outputs is one small table in `telemetry.rs`, replaceable without touching the feed or the records.
- `kabl-visual` receives records and a look name, nothing else. It has no graph type, node trait, look file format or patch access, and there is no patch schema change. Both looks read one shared block of inputs.

**What in the plan still favours a concept**

| Item | Favours | How binding |
|---|---|---|
| Sidecar with its own window | A separate output window. Disfavours live previews inside the editor, such as node thumbnails or one shared canvas: those need frames copied or shared between processes. | **Strongest.** The kill test may settle the *output* process, but not where editor previews are drawn. |
| kabl-ui draws with `glow`, not wgpu | The same: an embedded preview needs a renderer change or a copy | Already so in V1; not changed here |
| Records go one way, audio to video | Concepts where video only listens. Shared nodes that drive audio from video need a return path. | Open; can be added |
| Sources are rack modules, chosen by module kind, with a role hint | Looks that bind themselves to the music, over wiring by hand | Weak; one table |
| The lattice look draws the sequencer rows | A picture derived from the rack | None; throwaway |

**Now out of date in `KABL_V2_PLAN.md`:** the node view as a second view of the *same* patch (lines 43, 95), and the V1.1 bindings inspector (line 88). Don't take later slices from those parts until the UI is chosen.

## 3. Edits to the briefs

### The contract
Replace the comment on `Kind::Source`:

```rust
    /// One source of the table: output port `index` of module `data`. `value` voice count.
    Source,
```

Replace the comment on `Role`:

```rust
/// A hint for drawing. The identity of a source is its module and output port.
```

No field, size or value changes.

### All three briefs
- **Branch:** `claude/av-<slice>, from origin/claude/av-main`. PRs target `claude/av-main`, never master. Create it with `--no-track`.
- **Constraints, add:** "Work in the kabl-av clone. No editor UI, node view, bindings inspector or change to any existing kabl screen."
- **Scratch, replace the path:** `.claude/tmp/<slice>/` inside the AV checkout, instead of the path under the V1 checkout.
- In "Done means", read `origin/master` as `origin/claude/av-main`.

### av-bus
- **Facts, replace the start of "Sources by role":** "`Source.index` is always the output port. The tapped outputs are one table in `telemetry.rs` (module kind, port, role)." The outputs listed there stay the same.
- **Done means 3, append:** "Each Source record names the right module id and output port."

### av-visual
- **Scope In, add:** `THIRD-PARTY-NOTICES.md`; remove it from Out. That makes nine files.
- **Constraints, add:** "Both looks read one shared input block filled from the scene. No graph type, node trait, look file format or patch reading."
- **Done means, add:**
  - `9. The notices match the lock: python3 -I packaging/gen-notices.py prints exactly THIRD-PARTY-NOTICES.md, and cargo deny check licenses passes (locally or in the CI licenses job).`

### av-live
- **Branch:** the extra "merge the integration branch" step is gone.
- **Constraints, add:** "`crates/ui` is touched only because kabl-ui is the one live audio host. The changes are the ring, the pump and the child process, all behind `av`. Nothing is drawn."
- **Deliverables, replace the D-04 item:** "A D-04 recommendation for the *output window* only, with one paragraph on what it would cost to show frames inside the editor."
- **Done means, add:**
  - `9. No drawing code changed: git diff --name-only origin/claude/av-main -- crates/ui lists only Cargo.toml and src/app/{mod,av,audio,callback}.rs.`

## 4. For the coordinator

**Order**
1. Set-up steps 1-4.
2. In parallel: av-bus (laptop) and av-visual (cloud container or laptop).
3. Sync if master moved, then merge av-bus.
4. av-visual merges `origin/claude/av-main`, regenerates the notices, and merges.
5. Sync, then av-live alone on the laptop. Then the owner session.

`slice new` will refuse the second slice because both list `Cargo.lock`. That overlap is intended: pass `--force`, with av-bus merging first.

**Needed from the owner**
1. **The `.nonslop.toml` edit** in set-up step 3. Without it the two slices cannot run in parallel in one clone.
2. **The separate clone** with its default-branch ref pointed at `claude/av-main`: yes or no. *Recommend yes.*
3. **Does "V1.1 first visuals" still stand as a release?** (a) V1.x stays audio-only and all visuals ship as V2; (b) V1.1 still ships first visuals from the V2 branch. *Recommend (a)*: it matches full separation. It does not block M1.

The three earlier questions (which looks, which piece, phone video) are unchanged, and none of them blocks the first two slices.

### Critical Files for Implementation
Read these from origin/master; the root checkout's copies are stale.
- /secondary/Programming/Github/kabl/crates/engine/src/compile.rs
- /secondary/Programming/Github/kabl/crates/engine/src/patch_engine.rs
- /secondary/Programming/Github/kabl/crates/ui/src/app/audio.rs
- /secondary/Programming/Github/kabl/.github/workflows/ci.yml
- /secondary/Programming/Github/kabl/.nonslop.toml