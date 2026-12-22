# av-docs-3: put the decided concept, the colour study and the build plan into the V2 line

The PNG pictures are not in the repository; the script next to each set of HTML makes them, for the colour study `KABL_BROWSER=/path/to/chrome SCRATCH=/some/dir sh docs/av/concepts/d-planes/colours/src/shoot.sh compare`.

## Task
The owner answered three review rounds on 2026-12-22. The papers that carry those answers exist only as untracked files in the main checkout. This slice puts them into `claude/av-main` so that builders and reviewers read them from their own branch, and fixes three small faults a reviewer left open on the last docs pull request (#418).

It is a copy-and-tidy slice. It changes no decision and no wording of a decision.

## Branch
claude/av-docs-3, from origin/claude/av-main

## Requires
PR #418 merged into `claude/av-main` (done 2026-12-22, commit 8ab986c0).

## Scope
In: docs/av/STATE.md, docs/av/BUILD-PLAN.md, docs/av/briefs/*.md, docs/av/concepts/first-start.md, docs/av/concepts/d-planes/concept-v2.md, docs/av/concepts/d-planes/colours/*, docs/av/concepts/d-planes/colours/src/*, docs/av/concepts/d-planes/positions/*.html
Out: everything outside `docs/av/`; `docs/av/MARKET.md` (the owner decided it stays out of the public repository: never copy, quote or name its contents); `.gitignore`; every PNG (the repository ignores `docs/**/*.png` on purpose: do not force-add one).

## Facts
- Source of every file is the main checkout, `/secondary/Programming/Github/kabl-av/docs/av/` (2026-12-22). Copy from there into your worktree with `cp`; never edit the main checkout.
- Files to copy, all untracked there: `BUILD-PLAN.md`; `briefs/columns-proof.md`, `briefs/picture-join.md`, `briefs/shape-sound.md`, `briefs/av-docs-3.md`; `concepts/first-start.md`; `concepts/d-planes/concept-v2.md`; in `concepts/d-planes/colours/` the file `colours.md`, every `.html` file and the folder `src/` without `__pycache__`.
- `STATE.md` is tracked and modified in the main checkout; the main checkout's copy is the newer one. Copy it over the branch's copy as it is. Do not edit it: the coordinator owns it.
- The repository is public. Before committing, search what you copied for home paths (`/home/`), e-mail addresses, `claude.ai` links, and any remark about where the owner is or works. Report each hit; remove it only where the sentence still reads true without it, otherwise report BLOCKED with the line.
- PNGs are not in git. A reader of the repository gets them by running the script next to the HTML (`colours/src/shoot.sh` for the colour study; the positions folder has its own way, find it in `docs/av/concepts/d-planes/src/` or say that there is none).

## Constraints
- No change to the meaning of any decision, proposal or number. Where a sentence must change, change the least.
- Markdown and HTML only. No new tool, script or dependency.

## Edges
- A copied file that already exists in the branch with other content: the main checkout's copy wins; list the file in the PR body.
- A link to a PNG: keep the link, and make sure the same document says once, near its top, that the pictures are not in the repository and names the command that makes them. Do not repeat that sentence at every link.
- `src/shoot.sh` or another copied script holding an absolute path of this machine: report it; replace it by a path relative to the script only if the script still runs (run it once to check, writing its PNGs where it writes them now).

## Deliverables
PR to `claude/av-main`. The PR body lists the files added, the three faults fixed with file and line, and every hit of the public-repository search with what was done about it.

## Done means
1. Every file named in Facts is in the branch and equal to the main checkout's copy except for lines this brief told you to change; `diff -r` between the two `docs/av/concepts/d-planes/colours` folders, PNGs and `__pycache__` left out, shows only those lines.
2. `git ls-files docs/av | grep -c 'MARKET'` prints 0 and `git ls-files 'docs/av/**/*.png' | wc -l` prints the same number as on `origin/claude/av-main`.
3. Each of `docs/av/concepts/d-planes/positions/*.html` shows the words "Proposal, not built" in its visible header; `grep -L 'Proposal, not built' docs/av/concepts/d-planes/positions/*.html` prints nothing.
4. Every document in scope that links a PNG says once where the pictures come from; `grep -l '\.png' <the markdown files in scope>` and the list of files holding that sentence are the same list.
5. `grep -rnE '/home/|@[a-z0-9-]+\.(com|org|net)|claude\.ai' docs/av` prints nothing, or only lines the PR body lists with a reason.
6. `slice verify claude/av-docs-3` passes.
