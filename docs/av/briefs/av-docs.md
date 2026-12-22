# av-docs: V2 state, briefs and UI concepts

## Task
Put the V2 coordinator's state file, the slice briefs and the three UI concepts on the V2 branch, so they are not only on one disk.

## Branch
claude/av-docs-2, from origin/claude/av-main

## Requires
Nothing.

## Scope
In: docs/av/**
Out: everything else

## Edges
none

## Done means
1. `git diff --name-only origin/claude/av-main...origin/claude/av-docs-2` lists only paths under docs/av/, among them STATE.md, the briefs, SPEC.md and one concept.md for each of the three concepts.
2. No file over 300 KB is added: `git ls-tree -r -l origin/claude/av-docs-2 docs/av` shows none.
