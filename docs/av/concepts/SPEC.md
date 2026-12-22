# kabl V2 audiovisual: UI/UX concept spec (shared by three designers)

## The owner's words (2026-12-21)
"For V2 we want it done completely separately from V1 work, we need to design the UI/UX perfectly so it makes sense, the idea was
`synth` like for audio and `patchgraph like blender or whatever` like for video right? With shared data/nodes/whatever"

## What that means
- kabl today is a modular synth: a rack of modules with knobs, jacks and cables, plus Perform and Sounds screens.
- Audio stays synth-like: the rack.
- Video is built in a node graph, like Blender's node editors: typed sockets, data flowing left to right, a live result.
- The two share things: signals (envelope level, sequencer step, gate, clock, macro, cue, note, audio ring), and some nodes that
  exist on both sides. HOW they share is the main design question. It must be obvious to someone who has never read a manual.
- Older docs assume "two projections of one patch" (every module visible in both views). That is one candidate, not a given.

## Read first (bounded reads)
Under /secondary/Programming/Github/kabl/.claude/worktrees/state-1218/ :
- docs/av-audit/KABL_V2_PLAN.md, KABL_AV_MOCKUP_BRIEF.md, KABL_AV_ARCHITECTURE_AND_COMPETITION_PLAN.md
- docs/design/BRIEF.md and docs/design/INTERACTIONS.md for the existing look; view two or three PNGs under docs/design/redesign/g4/
  (graphite dark theme, paper light theme). Mockups must look like the same product.

## Same example in every concept (so they can be compared)
Patch: Sequencer (clock) -> notes and steps; Osc -> Filter -> VCA -> Out, ADSR on the VCA; macro "Bloom".
Video: a noise field and a ring shape, composited, through feedback, to Video Out.
Links: ADSR level -> field brightness. Sequencer step -> a ring spawns. Macro Bloom -> filter cutoff AND field scale.

## Tasks every concept must answer, step by step (clicks and what is on screen)
T1 First minute: open a piece that already has visuals, see them move, find out what drives them.
T2 Make the ring pulse from the kick instead of the sequencer.
T3 Build a visual from an empty graph to a first picture.
T4 Turn one macro and move sound and picture together.
T5 Find why the picture is black (or why the ring does not move).
T6 Perform live: picture on a second display, controls on the laptop at 1280x800.
T7 Someone who only makes audio never has to see any of this.

## Deliverables, in your own folder only
1. `concept.md`, at most 150 lines: the idea in two sentences; the screen layout; what is shared and how it looks on each side; socket and
   cable language (colour AND shape); the seven tasks; keyboard and mouse basics; what is weak about this concept, honestly;
   which existing kabl UI it reuses; what the data model needs.
2. Static HTML mockups (plain HTML/CSS/inline SVG, no network, no libraries), each rendered to PNG at 1440x900:
   `1-audio.png` (audio workspace), `2-video.png` (video workspace), `3-link.png` (the moment of linking a sound signal to a visual parameter),
   `4-perform.png` at 1280x800. Dark theme. Real labels, no lorem ipsum, no invented specs or claims.
3. Look at every PNG yourself and fix overlaps, clipped text and unreadable sizes before you finish.

## Rules
- Write only inside your own folder under .claude/tmp/av-ux/. No repo files, no git, no cargo, no GPU programs, no audio.
- Never write to /home or /tmp. Headless browser: put its profile and cache in your folder (`--user-data-dir`), run it under
  `systemd-run --user --scope --slice=kabl.slice -p MemoryMax=2G`, and delete the profile when done.
- No names, email addresses or project details in any outside request. Web lookups of other tools' interfaces are fine and useful:
  Blender (geometry and compositor nodes), TouchDesigner, Notch, Houdini, Unreal Niagara, Resolume Wire, Bitwig Grid, Max/Jitter.
- Final message: the idea in three sentences, its biggest strength, its biggest weakness, and the file paths.
