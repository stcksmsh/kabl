# Concept D: two planes and pillars

## The owner's words (2026-12-21)
"The idea is for it to be a truly AV synth. So it's not audio that then drives a video. It's one program. It's not video bolted on top as a
visualizer, correct? It should be comprehensive. It should be its own suite. So that's why I don't really like the idea of A alone, because it
being two separate tabs, and that isn't my idea. My original idea was basically, imagine two separate planes. One of them is audio, the other is
visual. They're stacked one on top of each other, completely parallel. And then you have modules that can basically act as pillars. They go from
one plane onto the other. They have perhaps even inputs on both sides and outputs on both sides, but they have joint compute, joint state, joint
something, right? Of course, this isn't mandatory. You could always just use an ADSR from sound and pipe its output into video. ADSR isn't fed
through the video layer anywhere, and its output is used on both ends. Unsure."

Earlier the same day: audio is "`synth` like", video is "`patchgraph like blender or whatever` like", "with shared data/nodes/whatever".

## What is fixed
- One instrument. Sound and picture are equal: either can start a piece, and either can change the other.
- Two parallel planes in one space, not two tabs and not two documents. The other plane is never simply gone.
- Pillars: one module, one state, standing in both planes, with inputs and outputs on both.
- Pillars are optional. A signal from a plain module on one plane can also be used on the other.

## The coordinator's starting proposal (improve on it, or replace a part and say why)
- **Like a circuit board with two layers.** Both planes share one coordinate system. A pillar stands at the same spot in both. When you go from one
  plane to the other the pillars stay put and everything around them changes. The other plane shows through, dimmed.
- **Three kinds of thing cross the gap:**
  1. a module on one plane only;
  2. a *through-wire*: an output on one plane used on the other (the ADSR case), in either direction;
  3. a *pillar*: one state that both sides feed and both sides read.
- **The test for a pillar:** it makes or takes something on both planes. An ADSR does not, so it stays an audio module with a through-wire.
- **Views of the one space:** audio plane in front, visual plane in front, and a tilted view with both planes and the pillars standing between them.
  Decide whether the tilted view is for editing or only for overview, and what a split of both planes looks like on a large screen.

## Hard questions to answer, not avoid
1. The audio plane is today's rack: rails, fixed-height panels. The visual plane is a free graph. How do the two share positions? What happens
   to the visual layout when a rack module moves?
2. How does the other plane show through without making the front one unreadable, on a patch with 27 sound modules and on an empty one?
3. What does a pillar look like from each side, so it is obviously one object? Which knobs show on which side?
4. How is a through-wire drawn on both planes, and how do you make one by hand?
5. Sound can never wait for the picture. A signal from picture to sound arrives at least one video frame late. How does the interface show that
   honestly, without a lecture?
6. How does someone who only makes audio never meet any of this?

## Pillar examples: draw at least three, with real ports on both sides
Ideas, not a list to accept: a shape that is heard as a waveform and seen as a line; a scanner that reads a line of the picture as a waveform;
particles where a note makes one and a collision makes a note; one feedback loop heard as an echo and seen as a trail; clock, sequencer and
macros as the plainest pillars. Drop those that do not hold up and say why. Do not claim that any of them exists today.

## Example patch
As in SPEC.md (Sequencer, Osc, Filter, VCA, ADSR, Out, macro Bloom; Field, Ring, Composite, Feedback, Video Out), plus one real pillar that
makes both sound and picture, and one signal that goes from picture to sound.

## Tasks to answer step by step (what the hands do, what is on screen)
T1 First minute with a finished piece: see and hear that sound and picture are one thing.
T2 Pipe an ADSR into brightness. T3 Place a pillar and wire it on both planes. T4 Make the picture change the sound.
T5 Start a piece from the picture. T6 Find what a signal does on the other plane. T7 Play live at 1280x800, picture on a second display.
T8 Audio only.

## Deliverables, in `docs/av/concepts/d-planes/` only
1. `concept.md`, at most 150 lines: the idea in two sentences; the space and its views; the three kinds of crossing and how each looks; pillar
   anatomy; the six hard questions; the eight tasks; keyboard and mouse; what is weak, honestly; what it reuses from kabl and from concepts A, B
   and C; what the data model needs.
2. Static HTML mockups (HTML, CSS, inline SVG; no network, no libraries), each rendered to PNG at 1440x900:
   `1-audio-front`, `2-visual-front`, `3-tilted` (both planes, pillars standing), `4-pillar` (one pillar from both sides, large),
   `5-through-wire` (the moment of making one), and `6-perform` at 1280x800. Dark theme, real labels, no lorem ipsum.
   `1` and `2` show the same patch, with the pillars at the same screen positions, so flipping between the two files proves the idea.
3. Look at every PNG yourself. Fix overlaps, clipped text and unreadable sizes before you finish.
