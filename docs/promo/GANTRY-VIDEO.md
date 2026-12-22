# Gantry video

A promo video of the factory piece Gantry (`patches/presets/gantry`), the whole song, drawn with
the real kabl UI. The song plays from its own cue score through the engine, offline, and the same
run gives the picture and the sound: every pad that lights, knob that turns and cable that glows
is the song at that moment.

- Look B, dark; 1920x1080; 60 frames a second of virtual time (a slow software renderer gives the
  same clip); H.264 yuv420p and AAC 320k; 48 kHz.
- 132 BPM: one bar is 1.818 s. Bar 0 is the clock's Run at 0.5 s. The song is 112 bars, the
  clock stops at 204.136 s, then 2.5 s of tail: 206.6 s in all.
- Every cut is on a bar line. Captions: one line, lower third, on a dark plate, in and out over
  half a beat on their bar lines.

The shot list is data: `docs/promo/gantry-video.json`. The tool is
`tools/examples/gantry_video.rs`.

## Storyboard

| Bars | Song (cue) | Shot | Caption |
|---|---|---|---|
| 0-2 | Intro: kick, hats | Black, title card "kabl", under it "Gantry: a whole techno track in one patch"; dissolves to the Rack over bar 2 | - |
| 2-8 | Intro, Drums Full at 4 | Rack, whole patch fitted, slow push toward the drums (to 1.25) | 3-7: "One patch: N modules, M cables" (counted from the patch: 87 / 150) |
| 8-16 | Pads | Rack framed on the Pads and Mix cards (`pads`); cut at 12 to the master filter and Climb's cables (`climb`) | - |
| 16-24 | Verse (stab enters) | Perform: the Verse pad lights on the cut | 17-21: "Eleven sections, launched as cues on the bar" |
| 24-32 | Build | Perform, macro rings moving; cut at 28 to the Rack on the Stab card (`stab`) | - |
| 32-40 | Rise | Rack at 100 % on the MACROS module (`acid_knob`), selected with the Focus cable view; a ring marks the Acid knob, which turns as the cue moves it, and its six cables glow; slow push toward it (to 1.2). Cut at 36 to where the cables land, all six on the Stab card (`acid_close`), MACROS still selected | 33-36: "One knob, six destinations"; 37-39: "Acid: the stab from pluck to punch" |
| 40-56 | Drop (Stab Busy at 48) | Split screen: Rack on the left, Perform (Drop pad lit) on the right. The left half frames the Drums and Stab cards (`drop`); cut at 48 to the Drums card (`drums`) | - |
| 56-72 | Break | Perform (Break pad); cut at 64 to the Rack on the Stab card (`stab`) | 57-61: "Part groups switch the drums and the stab on their own" |
| 72-80 | Rise again | Rack on Climb's cables and the Mix card with the output (`climb_master`), push toward the master (to 1.2) | - |
| 80-96 | Peak (Stab Drive at 88) | Perform, every ring full; cut at 88 to the Rack, whole patch | - |
| 96-104 | Outro | Rack, slow pull back out to the whole patch (1.3 to 1) | - |
| 104-112 | End, Fade 2 | Rack, the picture dims with the fade (to 60 %) | - |
| 112-end | tail | End card: "kabl 1.0", "Microsoft Store and GitHub", "github.com/stcksmsh/kabl"; picture and sound fade out | - |

### Rough cut (31 s): bars 31-48

The `rough` cut in the shot list, to judge the look before the full render.

- 31-32: the title card over the end of the Build, dissolving over the last beat; the Stab card.
- 32-40: Rise, Rack on MACROS with the Acid knob marked, both Acid captions; cut at 36 to where
  Acid's cables land, the Stab card.
- 40-47: Drop, split screen Rack (`drop`, the Drums and Stab cards) | Perform.
- 47-48: end card over the drop; picture and sound fade out.

## The shot list

`gantry-video.json` holds the patch, the song length and tail, named groups, and the cuts
(`full`, `rough`). Gantry is grouped into seven composites (Drums, Rumble, Stab, Keys, Pads, Mix,
Riser); the rack shows each as one card, and only the macros, cues, clock, MIDI input and output
as modules. A group is what the rack draws at the top level: module ids (`ids`, only modules
outside the composites), composite cards by name (`composites`), or a macro knob by name
(`"macro": "Acid"`): the macro module and every module its cables reach, read from the patch,
where a module inside a composite counts as its card (`"knob": false` leaves the knob's module
out, `"reach": false` what its cables reach). A group naming a module inside a composite is an
error: name the composite. A cut has its bars, its
shots, captions, title card and end card.

A shot starts on its `bar` and runs to the next shot. `view` is `rack`, `perform` or `split`
(Rack left, Perform right, 960x1080 each). `frame` is a group or `whole`; a split shot frames a group, because the whole patch is
unreadable in a 960 px half. `push` scales the picture from 1 to `to` over the shot toward a
group; `pull` from `from` back to 1; `dim` darkens to that opacity. `select` names a group of one
module that the rack selects with the Focus cable view (its cables at full strength, the rest
faint). `mark` names a macro whose knob gets a ring, faded in over the shot's first beat and
scaled with the picture. The rack is always drawn at the zoom its frame chose: a push scales the finished
picture, because the rack switches label detail at fixed zooms and a zoom that crossed one would
make text pop mid-move (as in promo v2).

Captions are text with `{modules}` and `{cables}`, counted from the loaded patch, never written
in.

## How it works

- The cue score is what `presets_piece phrases` writes with `PP_RUN=1`, played the way the
  factory clip (`render_until`) plays it: clocks stopped, the first cue at once, Run at 0.5 s,
  each later cue launched half a bar early with its stored timing so it lands on its bar, the
  keys' chords as hits, Stop at the song end, then the tail.
- A bar window starts the engine at bar 0 and runs it undrawn to the window, so a frame of the
  rough cut is the same as that frame of the full song. The pads, clocks and macro rings are told
  every cue on the way.
- Each frame renders the engine through the end of the frame, gives the UI what the app's audio
  thread would (face taps, sequencer steps and banks, clocks, morphs, LFO and delay states),
  draws the UI, then draws the finished frame (scale, dims, cards, captions) over a shot of it.
  Only the UI's view commands (face taps, the probe) reach the engine, so drawing cannot change
  the sound.
- Split shots are two deterministic passes: the main pass draws the Rack in the left half, a
  second engine run from bar 0 draws Perform in the right half at the same frames, and ffmpeg
  overlays its right half during the split shots. Both draw the same captions and cards. The
  tool compares the two runs' samples and prints the largest difference.
- The rack's camera is placed by the tool: a probe draw of the whole rack finds where every
  module and composite card sits, and each shot fits its group into the view (at most 100 %), kept on the patch.
- Face taps (what makes a cable glow): the engine reads at most 16 outputs, and only one output
  of each module, the first target naming it. The rack asks for its cables' sources in its own
  order, so of the MACROS module it usually read Climb's output and never Acid's. The tool puts
  first the outputs of the macros the shot shows (a macro group in its frame, push, selection or
  mark), then of any macro a cue is moving, then the rack's own list, and gives that to the engine.
  A macro's output carries its knob's value, so its cables glow as the cue raises it.
- The rack draws a knob from the document, which keeps the stored value while a cue morphs a
  macro. Every frame the tool copies the engine's current value of each macro a morph drives or
  holds into the document the rack draws (and into its saved state, so no unsaved mark appears),
  so the MACROS knobs turn with the cues, as Perform's rings do. The engine never sees that
  document.

## Sound

The song's own mix, unchanged except one gain for the whole song: the one that brings its
integrated loudness to -14 LUFS, unless the true peak would pass -1 dBTP (less 0.05 dB for
loudnorm's two-decimal print), measured with ffmpeg's loudnorm over the whole song and tail. No
limiter or compressor is added. The fade-out is only under the end card. A window (the rough cut)
uses the whole song's gain: it renders the song undrawn first to measure it (or takes `--gain`).

Gantry as stored measures -19.95 LUFS with a -4.34 dBTP true peak, so gain alone cannot reach
-14 LUFS: the peak stops it at +3.29 dB, -16.66 LUFS and -1.05 dBTP.

## Rendering

From the repository root:

```sh
cargo build --release -p kabl-tools --example presets_piece --example gantry_video
PP_RUN=1 target/release/examples/presets_piece phrases /tmp/score.json

# the rough cut (bars 31-48): 25 minutes on four cores with a software renderer
xvfb-run -a -s "-screen 0 1920x1080x24" target/release/examples/gantry_video video \
  docs/promo/gantry-video.json /tmp/score.json rough-cut.mp4 --cut rough --stills stills/

# the whole song (not rendered yet; by the rough cut's rate, roughly 1.5 hours)
xvfb-run -a -s "-screen 0 1920x1080x24" target/release/examples/gantry_video video \
  docs/promo/gantry-video.json /tmp/score.json gantry.mp4

# any bars of the full cut, e.g. the drop: --bars 40-56 (96- runs to the end with the tail)
```

It writes `OUT.mp4`, `OUT.wav` (the window's mix with the gain and fade, 32-bit float) and stills
of the finished video just after each cut, in the middle of long shots and captions, of the title
and of the end card (`OUT-stills/`, or `--stills DIR`). `gantry_video audio SHOTS SCORE OUT.wav`
writes the whole song's mix and prints its loudness before and after the gain; `gantry_video list
SHOTS SCORE [--cut C]` prints the groups, the shots, captions and cards on their frames. Nothing
is played on an audio device.

## Shorts

`docs/promo/gantry-short.json` holds two ideas of 14.7 s, each wide (1920x1080) and vertical
(1080x1920, framed for itself), 60 frames a second, with the last 2 s on the end card:

- `knob-wide`, `knob-vertical` (bars 35-43.1): the Climb knob turns up, the camera follows its
  cables down the rack, comes back to the knob while the light goes down, and on the Drop the
  rack lights up; then closer on the cables, pulsing: where they land in the mix (wide) or at
  the jacks they leave from (vertical).
- `signal-wide`, `signal-vertical` (bars 36-44.1): the drum grid with the camera riding its
  playhead, then its gates, the kick, the mix and the sequencers in ever shorter cuts, the Drop
  pad waiting, and the rack on the Drop.

They are offline renders like the rest: the patch, its cables and every knob, meter and playhead
are the song's at that bar. What is added is the camera, the cuts, the light
going down before the Drop in the knob cuts, one caption and the end card.

A cut with a `film` (`size`, `over`: how many times larger the rack is drawn, and `caption`: the
height of the caption's middle, as a share of the picture) has a camera instead of `push`, `pull`
and `mark`:

- `camera` is a path of keys: at `bar` it looks at the place `at` (a hit name of the rack, such as
  `knob:1.m1`) moved `by` world units, seeing `high` world units from top to bottom, with the rack
  turned `turn` degrees (about its vertical axis, its horizontal axis, and the view's). `go` is
  the travel to the next key: `ease` (default), `in`, `out` or `linear`.
- `inside` opens a composite by name. `all_cables` keeps every cable bright with a `select`.
  `bump` is how much closer the camera jumps on every beat. `dim` darkens a shot from its start to
  its end by that share.
- The rack is drawn at the zoom the camera needs, seen in perspective and scaled down, so a move
  never enlarges a pixel. The app's bars, scrollbars and the pointer are outside the picture; two
  button labels the rack itself carries ("Repair", "Inspect internals") are left blank.
- The gain is measured on the clip's own window: one gain, no limiter. The sound starts with a
  5 ms ramp, because the clip starts mid-song.

```sh
# the screen holds the larger drawing; the font is for the caption and the end card
xvfb-run -a -s "-screen 0 3840x3840x24" target/release/examples/gantry_video video \
  docs/promo/gantry-short.json /tmp/score.json knob-wide.mp4 --cut knob-wide \
  --font JetBrainsMono-Bold.ttf

# stills of some bars only, with a list of the places a camera key can name
xvfb-run -a -s "-screen 0 3840x3840x24" target/release/examples/gantry_video video \
  docs/promo/gantry-short.json /tmp/score.json x.mp4 --cut knob-wide \
  --font JetBrainsMono-Bold.ttf --at 35,38.5,40.1 --stills stills/
```

JetBrains Mono (SIL Open Font License) is not in the repository; without `--font` the app's own
font is used.

## Seen in the rough cut

- Round 1: the split's left half framed the whole patch at 14 %, unreadable; the Acid shots
  framed the knob with all six destinations, so the whole rack and no knob in particular; the
  MACROS knobs kept their stored values while the cues moved them; and Acid's cables did not
  glow, because the engine read Climb's output of the MACROS module and no other.
- Round 2: the split shots frame groups (`drop`, `drum_grid`) at about 94 %; the Rise frames the
  MACROS module at 100 %, selected, with Acid ringed and turning (0.40 to 0.70 over bars 32-36;
  Climb, Rumble and Pump move too, the Rise cue moves all four), and the tool's log shows the
  engine reading Acid's output in both Rise shots. Under the Focus selection every MACROS cable
  is drawn at full strength, so Acid's glow is there but does not single its six cables out of
  the seventeen; the ring on the knob does that.
- Round 3, on the grouped rack (seven composites): the shots frame composite cards, not the
  modules inside them (the tool cannot open a composite, and an open composite would hide the
  selected MACROS module). The Stab card at 100 % for bar 31 and for where Acid's cables land;
  the Drums and Stab cards side by side at about 71 % in the split. On the card, Acid's six
  cables arrive as one cable into the Stab's `IN Acid` port, so "six destinations" is no longer
  visible as six cables. Whole-song loudness is unchanged (-19.95 LUFS, -4.34 dBTP, +3.29 dB);
  the rough-cut window measures -16.36 LUFS, -2.29 dBTP.
