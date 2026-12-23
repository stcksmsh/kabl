# Factory preset organisation

Status: decided (2026-12-19). Kosta answered D1 to D14
([section 8](#8-decisions-decided-2026-12-19)); this document now follows those
answers. No code and no preset changes yet. The migration runs as separate
slices. The few questions the answers raised are in
[Still open](#still-open).

The factory presets sound good, but their structure is wrong. Gantry and
Lichen wrap whole sounds into song-local composites ("pad", "stab"). Every
Groove and Piece builds its voices inline. So the same bass is copied a dozen
times, and no copy can be found, reused or fixed in one place. This document
sets out the kinds a preset can be, audits all 100 presets in
`patches/presets/`, maps every sequenced part to a sound preset, designs the
kit, and says how references, freezing and migration work.

Sources: every claim about a preset comes from its `sound.toml` and
`checkpoint.json` (modules, params and cables). The library vocabulary comes
from `crates/ui/src/library.rs` (`SHELVES`, `CATEGORIES`, `Meta`). The drum
voices come from the `drum.*` module definitions. The composite bank comes
from `docs/composites/FACTORY-BANK.md`.

Contents:

1. [Kinds](#1-kinds)
2. [Audit of all 100 presets](#2-audit-of-all-100-presets)
3. [Sound parts of every Groove and Piece](#3-sound-parts-of-every-groove-and-piece)
4. [Kits](#4-kits)
5. [References, loops, freezing and migration](#5-references-loops-freezing-and-migration)
6. [Tags and descriptions](#6-tags-and-descriptions)
7. [Patches outside `patches/presets`](#7-patches-outside-patchespresets)
8. [Decisions (decided 2026-12-19)](#8-decisions-decided-2026-12-19)
9. [Mockups](#9-mockups)
10. [Still open](#still-open)

## 1. Kinds

There are six kinds. A kind is what a preset *is*. A category is the shelf it
sits on in the browser.

| Kind | What it is | May contain | May not contain | Browser categories |
|---|---|---|---|---|
| Sound | One playable instrument. It takes MIDI and macros and makes sound. One sound may cover several variants through its knobs and macros (D7). | `midi.in`, oscillators, filters, envelopes, LFOs, up to 8 macros, factory composites that are building blocks, a read-only tempo input (D1). Its own FX (delay, reverb, chorus) sit in a marked FX partition ([section 5.1.1](#511-the-fx-partition-d2)). | A sequencer (`seq`, `drum.grid`, `random` used as a note source), a clock (any `clock` or `clock.div` module), cues, other presets by reference. It never makes sound without MIDI input. | Bass, Lead, Keys, Pad, Pluck, Strings, Wind, Voice, FX |
| Percussion hit | A Sound that is one drum hit: kick, snare, clap, rim, snap, hat, tom, cymbal, shaker and so on. One MIDI note fires it. Velocity sets level and accent. A hat may use the mod wheel to move from closed to open. | One `drum.*` voice. Rim, snap, shaker, cymbal, ride and cowbell get new `drum.*` modules first (D9). Its own short FX (drive, EQ). Macros. | Everything a Sound may not contain. More than one hit (that is a kit). | Percussion (filter: Hits) |
| Kit | One structure that plays several hits from MIDI notes. It has slots. Each slot holds a reference to a hit, a note, a level, a pan and a choke group. See [section 4](#4-kits). | Slots (references to hits), the note map, per-slot level, pan, tune and choke, one optional bus FX (glue, tone). Macros that move several slots (Tune, Decay, Drive, Tone). | A sequencer, clock or cues. Inline drum voices (a hit is always a reference). | Percussion (filter: Kits) |
| Loop | A bare sequenced idea that repeats and is meant to be played over. It is not a song (D12). | Sequencers and a clock, references to sounds and to one kit, macros, post FX (echo, delay, reverb, room, chop, bus compression and drive). Trivially simple inline voices and patch-local composites (D14). A played part on `midi.in` that references a sound. | An arrangement: cues, sections or scenes. Inline copies of factory sounds. | Loops |
| Piece | A whole, full song (D12). Sequencers, macros, cues and post FX arrange sound into sections. | Everything a Loop may contain, plus cues (`cue` modules and cue pads) and sections. | Inline copies of factory sounds or kits. | Pieces |
| Composite | A reusable building block that is not a whole sound: an FX chain, a send bus, an oscillator stack, an envelope helper. A bank composite lives in the composite bank (`composites/<name>/vN.json`), not in the preset library. A patch-local composite lives inside one patch (D14). | Any modules, with named ports and controls. | In the bank: a whole playable sound (that is a Sound preset), a part cut out of one song, a sequencer bundled with a voice, an FX chain that is not truly reusable (D14). | Not a preset. A bank composite is shown in the module palette's composite bank. A patch-local composite is shown as local to its patch and never in the bank palette. |

Rules that follow from the table:

- A Sound, hit or Kit has `sequence = false`. A Loop or Piece has
  `sequence = true`. The `Meta.sequence` flag stays and is set from the kind.
  The 10 Sounds that contain a clock today (section 2) have `sequence = true`.
  Their clock is replaced by a read-only tempo input module (D1), and their
  flag becomes `false`.
- A Loop or Piece never stores a copy of a factory sound. It stores a
  reference ([section 5.1](#51-how-a-loop-or-piece-references-a-factory-preset)).
  The exceptions are trivially simple inline voices and patch-local composites
  for simple or non-reusable parts (D14).
- The factory composite bank keeps its building blocks: `kabl.amp-env`,
  `kabl.analog-voice`, `kabl.dual-osc`, `kabl.glue-bus`, `kabl.space`,
  `kabl.stereo-sum` and `kabl.tone-stage`. `kabl.drum-kit`,
  `kabl.sequenced-part` and `kabl.sequenced-part-sub` bundle a sequencer with
  whole sounds. They are parts, not building blocks, and they are retired (D6).

### 1.1 How a Loop differs from a Piece

The line is completeness (D12). A Piece is a whole, full song. A Loop is
barer and is not a song. How many patterns either one holds does not decide
it.

| | Loop | Piece |
|---|---|---|
| What it is | A bare idea: a groove, a riff, a bed. Not a song. | A whole, full song. |
| Arrangement | None. It plays the same way until stopped. | Yes. It has a shape from start to end. |
| Cues and sections | None. | Yes. Cue pads and `cue` modules switch sections. |
| What the player does | Plays over it on `midi.in`, rides the macros. | Performs it: fires cues, rides macros, plays over it. |
| Typical use | A backing groove to jam on, a starting point for a piece. | A finished track, as with Laundromat and Balcony. |
| Moving between them | Turning it into a song (adding sections and cues) makes it a Piece. The browser then moves it to Pieces. | Removing its arrangement makes it a Loop. |

A Loop never has cues, sections or scenes, so a sequenced preset with a `cue`
module or cue pads is always a Piece. The reverse check is a judgement: a Piece
must also be a whole song. Today `loading-dock` is the only Groove with cues
(5 `cue` modules). It is listed as a Piece; whether it is a whole song is in
[Still open](#still-open).

## 2. Audit of all 100 presets

Every directory in `patches/presets/` has one row. Columns: directory, name
(from `sound.toml`), current category, proposed kind, proposed category, and
action.

Actions:

- **Keep** means the preset stays as it is, apart from the tag and description
  pass in [section 6](#6-tags-and-descriptions).
- **Rebuild** means the preset is rebuilt from references, as mapped in
  [section 3](#3-sound-parts-of-every-groove-and-piece).
- **Merge?** points to a merge candidate in [section 3.5](#35-merge-candidates-against-existing-sounds), decided by a full-mix A/B (D8).
- **Clock** means the preset contains a `clock` module but no sequencer. A
  Sound may not contain a clock, so the clock is replaced by a read-only
  tempo input module (D1).

| Preset | Name | Current | Kind | Proposed category | Action |
|---|---|---|---|---|---|
| `acid-line` | Acid Line | Groove | Loop | Loops | Rebuild. Sounds: Acid Line Bass, Groove Keys. Kit: Groove Kit. |
| `acid-rain` | Acid Rain | Bass | Sound | Bass | Keep. Merge? Same oscillator graph as the octave basses (3.5). |
| `afterglow` | Afterglow | Lead | Sound | Lead | Keep. Clock: the clock gates a gain envelope and the delay; an LFO moves fine tune. |
| `automaton` | Automaton | Voice | Sound | Voice | Keep. |
| `balcony` | Balcony | Piece | Piece | Pieces | Rebuild. Its 9 bank composites dissolve into references: Dual Osc Filtered, Piece Voice ×4, Piece Keys. Kit: Drum Kit. Identity piece: rebuild second. |
| `boxwood` | Boxwood | Pluck | Sound | Pluck | Keep. |
| `brass-filament` | Brass Filament | Keys | Sound | Keys | Keep. |
| `brick-dust` | Brick Dust | Groove | Loop | Loops | Rebuild. Sounds: Dual Osc, Groove Keys. Kit: Groove Kit. Bus bitcrusher stays as post FX. |
| `cellar-door` | Cellar Door | Keys | Sound | Keys | Keep. |
| `chandelier` | Chandelier | FX | Sound | FX | Keep. |
| `checkerboard` | Checkerboard | Keys | Sound | Keys | Keep. |
| `cinder-block` | Cinder Block | Bass | Sound | Bass | Keep. Merge? Octave basses (3.5). |
| `cold-cut` | Cold Cut | Pluck | Sound | Pluck | Keep. |
| `concrete-cloud` | Concrete Cloud | Pad | Sound | Pad | Keep. |
| `copper-mile` | Copper Mile | Groove | Loop | Loops | Rebuild. Sounds: Dual Osc ×2 (bass, stab), Groove Keys. Kit: Groove Kit. Bus phaser stays. |
| `copper-wire` | Copper Wire | Bass | Sound | Bass | Keep. |
| `corduroy` | Corduroy | Keys | Sound | Keys | Keep. |
| `corner-store` | Corner Store | Groove | Loop | Loops | Rebuild. Sounds: Dual Osc Filtered ×2 (bass, stab), Groove Keys. Kit: Groove Kit. 5 bank composites become references. |
| `cotton-mill` | Cotton Mill | Pad | Sound | Pad | Keep. |
| `dead-calm` | Dead Calm | Piece | Piece | Pieces | Rebuild. Sounds: Piece Voice ×4, Piece Keys. Kit: Impact Kit (kick + tom). Bell and noise riser stay inline (D14). |
| `deep-field` | Deep Field | Pad | Sound | Pad | Keep. |
| `depth-charge` | Depth Charge | FX | Sound | FX | Keep. |
| `dry-cleaner` | Dry Cleaner | Pad | Sound | Pad | Keep. |
| `dry-creek` | Dry Creek | Pluck | Sound | Pluck | Keep. |
| `dune-buggy` | Dune Buggy | Groove | Loop | Loops | Rebuild. Sounds: Dual Osc (sub), Dual Osc Filtered (chord stab), Groove Keys. Kit: Groove Kit. |
| `estuary` | Estuary | Piece | Piece | Pieces | Rebuild. Sounds: Piece Voice ×9, Piece Keys. No kit. Drone and sea noise stay inline (D14). |
| `fault-line` | Fault Line | Groove | Loop | Loops | Rebuild. Sounds: Dual Osc Filtered (reese), Groove Keys. Kit: Groove Kit. |
| `fire-escape` | Fire Escape | Lead | Sound | Lead | Keep. |
| `fog-bank` | Fog Bank | Pad | Sound | Pad | Keep. |
| `gantry` | Gantry | Piece | Piece | Pieces | Rebuild. 7 song-local composites dissolve: rumble becomes Piece Voice, stab becomes Gantry Stab, keys become Piece Keys, drums become Gantry Kit, mix becomes post FX; pads and riser stay inline or patch-local (D14). |
| `glacier` | Glacier | Pad | Sound | Pad | Keep. |
| `glass-coast` | Glass Coast | Groove | Loop | Loops | Rebuild. Sounds: Dual Osc (bass), Dual Osc Filtered (arp), Groove Keys. Kit: Groove Kit. Bus chorus stays. |
| `glass-elevator` | Glass Elevator | Keys | Sound | Keys | Keep. |
| `glass-needle` | Glass Needle | Lead | Sound | Lead | Keep. |
| `gossamer` | Gossamer | Pluck | Sound | Pluck | Keep. |
| `gumdrop` | Gumdrop | Pluck | Sound | Pluck | Keep. |
| `gutter` | Gutter | Bass | Sound | Bass | Keep. |
| `hand-bell` | Hand Bell | Keys | Sound | Keys | Keep. |
| `horn-section` | Horn Section | Lead | Sound | Lead | Keep. |
| `hot-wire` | Hot Wire | Lead | Sound | Lead | Keep. |
| `lamp-oil` | Lamp Oil | Groove | Loop | Loops | Rebuild. Sounds: Dual Osc (sub), Dual Osc Filtered (dub stab), Groove Keys. Kit: Groove Kit. The stab's own delay moves to a post FX send. |
| `lantern` | Lantern | Lead | Sound | Lead | Keep. |
| `laundromat` | Laundromat | Piece | Piece | Pieces | Rebuild. Its 6 bank composites dissolve into references: Piece Voice ×3, Piece Keys. Kit: Drum Kit. Identity piece: rebuild first. |
| `lichen` | Lichen | Piece | Piece | Pieces | Rebuild. Its 8 bank composites dissolve into references: Piece Voice ×3, Lichen Pluck ×2, Piece Keys. Kit: Soft Kit. Random melodies stay as sequencers. |
| `linoleum` | Linoleum | Keys | Sound | Keys | Keep. |
| `loading-dock` | Loading Dock | Groove | Piece | Pieces | Rebuild as a Piece (it has 5 cues; see Still open). Sound: Dock Stab. Kit: Dock Kit. Bass, played voice and riser stay inline (D14). |
| `loud-mouth` | Loud Mouth | Lead | Sound | Lead | Keep. Clock: synced LFO on the vowel, delay. Merge? With Vox Chop. |
| `low-tide` | Low Tide | Bass | Sound | Bass | Keep. |
| `matinee` | Matinee | Keys | Sound | Keys | Keep. |
| `maw` | Maw | Voice | Sound | Voice | Keep. |
| `neon-highway` | Neon Highway | Lead | Sound | Lead | Keep. |
| `oak-stave` | Oak Stave | Bass | Sound | Bass | Keep. Same oscillators as Oatmeal; the envelopes differ, so it is not a merge. |
| `oatmeal` | Oatmeal | Bass | Sound | Bass | Keep. |
| `oracle` | Oracle | Voice | Sound | Voice | Keep. |
| `ore-cart` | Ore Cart | Groove | Loop | Loops | Rebuild. Sounds: Dual Osc ×2 (bass, stab), Groove Keys. Kit: Groove Kit. Bus ladder stays. |
| `parquet-loop` | Parquet Loop | Keys | Sound | Keys | Keep. Clock: synced LFO on the cutoff, delay. |
| `pawn-shop` | Pawn Shop | Piece | Piece | Pieces | Rebuild. Sounds: Piece Voice ×3, Piece Keys. Kit: Drum Kit. Sub and vinyl noise stay inline (D14). |
| `picture-window` | Picture Window | Pad | Sound | Pad | Keep. |
| `pig-iron` | Pig Iron | Lead | Sound | Lead | Keep. |
| `pulpit` | Pulpit | Keys | Sound | Keys | Keep. |
| `pump-house` | Pump House | Pad | Sound | Pad | Keep. Clock: clock.div gates a gain envelope (pump), delay. |
| `rail-yard` | Rail Yard | Bass | Sound | Bass | Keep. Clock: as Pump House. Merge? With Steel Toe. |
| `rain-gutter` | Rain Gutter | Pluck | Sound | Pluck | Keep. |
| `rivet-gun` | Rivet Gun | Pluck | Sound | Pluck | Keep. |
| `roller-rink` | Roller Rink | Piece | Piece | Pieces | Rebuild. Sounds: Piece Voice ×5, Piece Keys. Kit: Drum Kit. |
| `rooftop` | Rooftop | Pad | Sound | Pad | Keep. |
| `rope-walk` | Rope Walk | Groove | Loop | Loops | Rebuild. Sounds: Glide Bass, Dual Osc Filtered (stab), Groove Keys. Kit: Groove Kit. Bus phaser stays. |
| `rosewood` | Rosewood | Pluck | Sound | Pluck | Keep. |
| `rubber-band` | Rubber Band | Bass | Sound | Bass | Keep. |
| `salt-flat` | Salt Flat | Pad | Sound | Pad | Keep. |
| `scaffold` | Scaffold | Keys | Sound | Keys | Keep. |
| `scrap-metal` | Scrap Metal | Groove | Loop | Loops | Rebuild. Sounds: Dual Osc (bass), Talk Stab, Groove Keys. Kit: Groove Kit. Bus bitcrusher stays. |
| `short-circuit` | Short Circuit | Lead | Sound | Lead | Keep. |
| `slab-city` | Slab City | Groove | Loop | Loops | Rebuild. Sounds: Glide Bass, Groove Keys. Kit: Groove Kit. |
| `slate-roof` | Slate Roof | Bass | Sound | Bass | Keep. |
| `snowmelt` | Snowmelt | Keys | Sound | Keys | Keep. |
| `sock-puppet` | Sock Puppet | Voice | Sound | Voice | Keep. Clock: synced LFO on the vowel. |
| `soft-sine` | Soft Sine | Lead | Sound | Lead | Keep. |
| `spark-plug` | Spark Plug | Pluck | Sound | Pluck | Keep. |
| `spillway` | Spillway | Piece | Piece | Pieces | Rebuild. Sounds: Piece Voice ×3, Piece Keys. Kit: Drum Kit. Sub stays inline (D14). |
| `spinet` | Spinet | Keys | Sound | Keys | Keep. |
| `spun-sugar` | Spun Sugar | Lead | Sound | Lead | Keep. |
| `static-garden` | Static Garden | Pad | Sound | Pad | Keep. |
| `steel-toe` | Steel Toe | Bass | Sound | Bass | Keep. Clock: as Pump House. Merge? With Rail Yard. |
| `still-water` | Still Water | Groove | Loop | Loops | Rebuild. Sounds: Dual Osc ×2 (bass, bell), Groove Keys. Kit: Still Kit. |
| `stoop-sale` | Stoop Sale | Groove | Loop | Loops | Rebuild. Sounds: Dual Osc ×2 (sub, seventh chord), Groove Keys. Kit: Groove Kit. Vinyl noise stays inline (D14). |
| `tail-light` | Tail Light | Bass | Sound | Bass | Keep. |
| `tar-pit` | Tar Pit | Bass | Sound | Bass | Keep. Same oscillators as Low Tide; the attack differs (8 ms against 109 ms), so it is not a merge. |
| `temple-bowl` | Temple Bowl | FX | Sound | FX | Keep. |
| `tidepool` | Tidepool | Pad | Sound | Pad | Keep. |
| `tin-roof` | Tin Roof | Keys | Sound | Keys | Keep. |
| `tin-voice` | Tin Voice | Pad | Sound | Voice | Keep. Move to Voice: formant filter on a saw and square, like the other Voice presets. |
| `turnstile` | Turnstile | Keys | Sound | Keys | Keep. Clock: as Pump House. |
| `undertow` | Undertow | Bass | Sound | Bass | Keep. |
| `updraft` | Updraft | FX | Sound | FX | Keep. |
| `velvet-tine` | Velvet Tine | Keys | Sound | Keys | Keep. |
| `vox-chop` | Vox Chop | Voice | Sound | Voice | Keep. Clock: synced LFO on the vowel, clock.div gates a gain envelope, delay. Merge? With Loud Mouth. |
| `waiting-room` | Waiting Room | Pad | Sound | Pad | Keep. Clock: gates a gain envelope and the delay. |
| `whiteout` | Whiteout | FX | Sound | FX | Keep. |
| `willow` | Willow | Pluck | Sound | Pluck | Keep. Uses `kabl.tone-stage` and `kabl.space`, which are building blocks, so it is already correct. |

Counts after the change:

- 76 Sounds, by category: Bass 14, Keys 16, Lead 12, Pad 13, Pluck 10,
  Voice 6 (Tin Voice joins) and FX 5.
- 14 Loops (the 15 Grooves less Loading Dock).
- 10 Pieces (the 9 Pieces plus Loading Dock).

Every one of the 100 presets has `keys = true` today, so every preset already
listens to MIDI.

Clock in sound presets (D1): 10 Sound presets contain a `clock` but no
sequencer. They are Afterglow, Loud Mouth, Parquet Loop, Pump House, Rail
Yard, Sock Puppet, Steel Toe, Turnstile, Vox Chop and Waiting Room. In every
one, the amp envelope is gated by `midi.in`. The clock reaches only
modulation: a gain envelope, an LFO, or the delay's tempo. So none makes a
note without MIDI. Example from `steel-toe`: `clock -> clock.div -> env.adsr
-> gain.gain_db`, while `midi.in.gate -> env.adsr -> vca.cv`. They still
break the rule that a Sound has no clock, and all 10 have `sequence = true`
today. Under D1 each one's `clock` is replaced by a new read-only tempo input
module. That module reads the tempo of whatever plays the sound (the Loop,
Piece or host) and cannot set or start it. It feeds the same targets the
clock fed (the gain envelope, the synced LFO, the delay's tempo), so the
tempo-locked movement stays. Each of the 10 then gets `sequence = false`. The
module is code work, so it is built before these presets change (migration
step 1). Its ports, and whether `clock.div` stays behind it or the module
offers the divisions itself, belong to that module's own slice.

## 3. Sound parts of every Groove and Piece

### 3.1 Mapping rule

A part maps to an **existing** preset only when its module graph matches. That
means the same oscillator waveforms and octave offsets, the same filter type,
and the same envelope class (attack under or over 50 ms, sustain zero or
non-zero). Each part was compared against the oscillator layers and amp
envelope of every Sound. Some come close on the oscillators: Cinder Block,
Rail Yard and Steel Toe are a saw over a square one octave down, like the
groove basses. But none also matches on unison, filter and envelope, and each
existing Sound carries extra modules (bitcrusher, clock pump, its own delay)
that the part does not have. So no part maps to an existing Sound. Where one
comes close, it is named as a merge candidate (3.5), to be settled by a
full-mix A/B (D8).

Between the parts themselves, the D7 rule applies to Grooves and Pieces
alike. A sound covers its variants through its knobs and macros, and a
reference stores the knob and macro values it uses (5.1). So:

- Parts whose module graph is the same become **one** new sound. Every
  difference between them (waveform, octave, unison, detune, pulse width,
  cutoff, envelope times) becomes a knob or macro, and each reference stores
  the values its part has today. A part's sound does not change, so every
  Loop and Piece still sounds the same after the migration.
- A part stays a separate sound only where the architecture truly differs.

"The same module graph" means the same module kinds, in the same order, with
the same cables between them. Three judgement calls:

- A trailing gain on a part is its level. The reference's Level field carries
  it, so it does not count.
- A module that the other parts would have to hold at a neutral setting to
  match (a slew at 0 ms, a filter wide open) counts as a difference. Adding a
  neutral module changes the graph, and an open filter is not exactly
  neutral.
- Filter order counts. A filter before the VCA and a filter after the output
  gain are different graphs.

Parts that are trivially simple (one oscillator into a VCA, no filter of its
own) and noise beds stay inline in their Loop or Piece (D14). They are listed
in 3.2 and 3.3 as "inline".

The sound names below are working names. Shared sounds get house-style names
in the tag pass, and piece-specific ones keep descriptive names (D11).

The new sounds, with the knobs that carry their variants:

| Sound (working name) | Category | Graph | Knobs and macros that carry the variants | Parts it covers |
|---|---|---|---|---|
| Groove Keys | Keys | `osc.va` → mixer → drive → ladder → VCA (amp envelope) → gain | Wave, Octave, Unison, Detune, Cutoff, Attack, Decay, Sustain, Release | the played voice of all 14 Loops |
| Dual Osc | Bass | 2× `osc.va` → mixer → VCA (envelope) → gain | Wave 1, Wave 2, Octave, Osc 2 pitch (semitones from osc 1), Osc 2 level, Unison, Detune, Pulse width, Attack, Decay, Sustain, Release | 5 octave basses, 4 sine subs, 2 stabs, a bell and a seventh chord (3.2) |
| Dual Osc Filtered | Bass | as Dual Osc, then SVF | as Dual Osc, plus Cutoff | 2 basses, 4 stabs and an arp in the grooves, plus Balcony Bass |
| Glide Bass | Bass | 2× `osc.va` with a slew on pitch → mixer → VCA → gain | as Dual Osc, plus Glide (slew time) | rope-walk bass (slew 1.5 ms), slab-city 808 (slew 0.1 ms) |
| Talk Stab | Voice | 2× `osc.va` through a formant filter and an SVF | Cutoff, Vowel, envelope | scrap-metal stab |
| Acid Line Bass | Bass | slew and crossfade on pitch, saw → ladder with accent envelope → accent VCA | Glide, Cutoff, Resonance, Accent | acid-line bass |
| Dock Stab | Pluck | `osc.va` → VCA → drive → gain | Pulse width, Drive, envelope | loading-dock stab |
| Piece Keys | Keys | `osc.va` → VCA (envelope 4/250/0.6/120) → ladder → gain | Wave, Unison, Detune, Cutoff | the played part of all 9 Pieces |
| Piece Voice | Pad | `osc.va` → VCA (envelope) → gain → SVF | Wave, Octave, Unison, Detune, Pulse width, Cutoff, Attack, Decay, Sustain, Release | 35 sequenced parts in 9 Pieces (3.3) |
| Lichen Pluck | Pluck | `osc.va` → ladder → VCA (envelope) → gain | Wave, Unison, Cutoff, Decay, Release | Lichen random melodies A (saw) and B (triangle) |
| Gantry Stab | Pluck | 2× `osc.va` + noise → SVF, ladder, three envelopes, slew, drive, compressor, limiter | the stab's own macros | gantry stab |

One preset has one category, but Piece Voice covers basses, pads, plucks and
bells, and Dual Osc covers basses, stabs and a bell. Whether such a sound is
split by category is in [Still open](#still-open).

### 3.2 Grooves

Every Groove except Loading Dock has the same played voice on `midi.in`: one
`osc.va` into a drive and a ladder filter at 3500 Hz, amp envelope
2/300/0.6/90. A filter envelope (2/200/0.3/100) exists but is not cabled. The
oscillator differs:

- saw at C4 with unison 2 in most;
- saw at C3 in Brick Dust, Fault Line and Glass Coast;
- square at C3 in Corner Store;
- triangle at C4 in Lamp Oil, Still Water and Stoop Sale;
- Acid Line opens the cutoff to 2600 Hz; Slab City uses detune 14, cutoff
  650 Hz and a slow amp envelope 80/900/0.55/800.

All of these are the same graph, so they are one sound, **Groove Keys**. The
Wave, Octave, Detune, Cutoff and envelope knobs carry the differences. Before
D7 this was three sounds: Groove Saw, Groove Tri and Soft Saw Pad. Every
Groove also has a master bus (drive, ladder, compressor keyed from the kick,
delay and reverb). That bus is the Loop's post FX and stays in the Loop.

Envelopes are written as attack / decay / sustain / release, in ms except
sustain. "Stored values" are the knob values the reference keeps.

| Groove | Part (graph from the file) | Maps to | Stored values that carry the difference |
|---|---|---|---|
| acid-line | 303 bass: seq12 notes, slide from seq13 through slew and crossfade, saw C2 into ladder 180 Hz res 0.25, accent envelope on cutoff, amp 1/160/0.8/30 | Acid Line Bass (Bass). The slide sequencer stays in the Loop and drives the sound's Glide macro. | its own values |
| acid-line | Played voice | Groove Keys | Cutoff 2600 Hz |
| brick-dust | Bass: saw C2 unison 2 + square C1, 1/160/0.8/40 | Dual Osc | Wave 1 saw, Wave 2 square, Unison 2, envelope |
| brick-dust | Played voice (saw C3) | Groove Keys | Octave C3 |
| copper-mile | Bass: saw C2 + square C1, 2/180/0.7/40 | Dual Osc | envelope |
| copper-mile | Stab: saw C4 unison 3 + square C3, 1/140/0/50 | Dual Osc | Octave C4, Unison 3, Sustain 0 (was Saw Stab) |
| copper-mile | Played voice | Groove Keys | defaults |
| corner-store | Bass (`kabl.sequenced-part-sub`): saw C2 + square C1, SVF, 1/140/0.4/40 | Dual Osc Filtered | Cutoff 8000 Hz, envelope |
| corner-store | Stab: square C3 + square C2, SVF 1900 Hz, 1/110/0/40 | Dual Osc Filtered | Wave 1 square, Cutoff 1900 Hz, Sustain 0 (was Square Stab) |
| corner-store | Played voice (square C3) | Groove Keys | Wave square, Octave C3 |
| dune-buggy | Sub: sine C2 + square C1, 2/300/0.7/60 | Dual Osc | Wave 1 sine (was Sine Sub) |
| dune-buggy | Chord stab: saw C3 unison 2 + square C2, SVF 2000 Hz, 1/130/0.4/30 | Dual Osc Filtered | Octave C3, Cutoff 2000 Hz (was Chord Stab) |
| dune-buggy | Played voice | Groove Keys | defaults |
| fault-line | Reese: saw C2 unison 2 detune 6 + square C1, SVF 8000 Hz, 3/400/0.9/60 | Dual Osc Filtered | Detune 6, Cutoff 8000 Hz (was Reese Bass) |
| fault-line | Played voice (saw C3) | Groove Keys | Octave C3 |
| glass-coast | Octave bass: saw C2 unison 2 detune 12 + square C1, 1/150/0.6/40 | Dual Osc | Detune 12 |
| glass-coast | Arp: saw C3 unison 4 + square C2, SVF 2400 Hz, 3/260/0.35/240 | Dual Osc Filtered | Unison 4, Cutoff 2400 Hz (was Saw Arp) |
| glass-coast | Played voice (saw C3) | Groove Keys | Octave C3 |
| lamp-oil | Sub: sine C2 + square C1, 6/500/0.8/200 | Dual Osc | Wave 1 sine, envelope |
| lamp-oil | Dub chord stab: saw C3 unison 3 + square G3, SVF 300 Hz, own delay, 3/220/0/110 | Dual Osc Filtered | Osc 2 pitch +7, Cutoff 300 Hz (was Dub Stab). The delay moves to the Loop's post FX as a send. |
| lamp-oil | Played voice (triangle) | Groove Keys | Wave triangle (was Groove Tri) |
| ore-cart | Rumble bass: saw C2 + square C1, 1/120/0.6/30 | Dual Osc | envelope |
| ore-cart | Stab: square C4 unison 2 + square C3, 1/100/0/40 | Dual Osc | Wave 1 square, Octave C4, Sustain 0 (was Square Stab) |
| ore-cart | Played voice | Groove Keys | defaults |
| rope-walk | Bass: saw C2 + square C1 with a 1.5 ms slew on pitch, 2/170/0.7/40 | Glide Bass | Glide 1.5 ms |
| rope-walk | Stab: saw C3 unison 3 + square C2 (level 0), SVF 2000 Hz, 1/160/0/60 | Dual Osc Filtered | Osc 2 level 0, Cutoff 2000 Hz (was Saw Stab) |
| rope-walk | Played voice | Groove Keys | defaults |
| scrap-metal | Bass: saw C2 unison 2 + square C1, 1/150/0.7/40 | Dual Osc | Unison 2 |
| scrap-metal | Talking stab: saw C3 unison 2 + square C2 through formant and SVF 2400 Hz, 1/130/0.4/40 | Talk Stab (Voice) | its own values |
| scrap-metal | Played voice | Groove Keys | defaults |
| slab-city | 808: sine C2 + square C1, 2/700/0.35/140, slew glide 0.1 ms | Glide Bass | Wave 1 sine, Glide 0.1 ms (was 808 Glide) |
| slab-city | Played voice: saw unison 2 detune 14, cutoff 650 Hz, slow amp 80/900/0.55/800 | Groove Keys | Detune 14, Cutoff 650 Hz, slow envelope (was Soft Saw Pad) |
| still-water | Slow bass: sine C2 + square C1, 200/800/0.7/1500 | Dual Osc | Wave 1 sine, Attack 200 ms |
| still-water | Bell: triangle C5 + square C4, 20/1200/0/1500 | Dual Osc | Wave 1 triangle, Octave C5, Sustain 0 (was Tri Bell) |
| still-water | Played voice (triangle) | Groove Keys | Wave triangle |
| stoop-sale | Sub: sine C2 + square C1, 3/300/0.6/80 | Dual Osc | Wave 1 sine |
| stoop-sale | Seventh chord: triangle C4 + square C3, 3/400/0.5/200 | Dual Osc | Wave 1 triangle, Octave C4 (was Seventh Chord) |
| stoop-sale | Vinyl noise | inline (D14) | |
| stoop-sale | Played voice (triangle) | Groove Keys | Wave triangle |
| loading-dock | Bass: saw unison 2 detune 12 into a VCA, 1/200/0.35/60 | inline (D14): one oscillator into a VCA | |
| loading-dock | Stab: square pulse width 35 unison 2, 1/20/0/60, through drive | Dock Stab (Pluck) | its own values |
| loading-dock | Played voice: one oscillator into a VCA | inline (D14) | |
| loading-dock | Noise riser | inline (D14) | |

### 3.3 Pieces

In every piece the played part (on `midi.in`) is the same graph: a saw at C4
with unison 2 or 3 (Lichen: triangle) into a VCA, then a ladder filter. It is
one sound, **Piece Keys**. Its graph differs from Groove Keys (the ladder
sits after the VCA and there is no drive), so the two stay separate. Most
sequenced piece parts are one oscillator into a VCA, a gain, then an SVF; they
are all **Piece Voice**.

| Piece | Part (graph from the file) | Maps to | Stored values that carry the difference |
|---|---|---|---|
| balcony | Bass (Sequenced Part + Sub): saw C2 + sine C1, SVF 600 Hz, 2/200/0.6/80 | Dual Osc Filtered | Wave 2 sine, Cutoff 600 Hz (was Balcony Bass) |
| balcony | Three chord voices (Sequenced Part ×3): saw C4 unison 3, SVF 2500 Hz, 20/400/0.6/300 | Piece Voice, three references | Octave C4, Unison 3, Cutoff 2500 Hz (was Balcony Chord) |
| balcony | Arp: triangle C5, SVF 6000 Hz, 1/300/0/100 | Piece Voice | Wave triangle, Octave C5, Cutoff 6000 Hz, Sustain 0 (was Balcony Arp) |
| balcony | Played: saw C4 unison 2 | Piece Keys | Unison 2 |
| balcony | Drum Kit composite, kick tune 55 Hz decay 280 | Drum Kit (kit) | Tune macro |
| dead-calm | Drone: saw C2 unison 6 detune 22, SVF 900 Hz | Piece Voice | Unison 6, Detune 22, Cutoff 900 Hz (was Dead Calm Drone) |
| dead-calm | Pad voices: saw C3 unison 4, detune 16 and 14, SVF 1800 and 2200 Hz, 1800/800/0.9/3000 | Piece Voice, two references | Detune 16 / 14, Cutoff 1800 / 2200 Hz (was Dead Calm Pad) |
| dead-calm | Cluster: triangle C3 unison 3 detune 45, SVF 300 Hz | Piece Voice | Wave triangle, Detune 45, Cutoff 300 Hz (was Dead Calm Cluster) |
| dead-calm | Bell: sine C5 into a VCA, 2/1500/0/1800, no filter | inline (D14) | |
| dead-calm | Played: saw C4 unison 3 | Piece Keys | Unison 3 |
| dead-calm | Noise riser | inline (D14) | |
| dead-calm | Drums: kick tune 40 decay 1800 (impact) and tom tune 90 decay 600 (heartbeat). The grid has steps only on these two rows. | Impact Kit (kit) | |
| estuary | Pads: 3× saw C3 unison 4, SVF 1400 Hz, 1500/800/0.9/2500 | Piece Voice, three references | Unison 4, Cutoff 1400 Hz (was Estuary Pad) |
| estuary | Bells: sine at C5, C5, C6 and C5, SVF 7000 Hz, 2/1800/0/2000 | Piece Voice, four references | Wave sine, Octave C5 or C6, Cutoff 7000 Hz, Sustain 0 (was Estuary Bell) |
| estuary | Drone: sine C1 into a VCA, 3000/800/0.9/3000 | inline (D14) | |
| estuary | Triangle C4 unison 3, SVF 5000 Hz, slow | Piece Voice | Wave triangle, Cutoff 5000 Hz (was Estuary Shimmer) |
| estuary | Saw C2 unison 2, SVF 500 Hz, slow | Piece Voice | Octave C2, Cutoff 500 Hz (was Estuary Low) |
| estuary | Played: saw C4 unison 3 | Piece Keys | Unison 3 |
| estuary | Sea noise | inline (D14) | |
| gantry | Rumble (gantry-rumble): saw C2, SVF 160 Hz, 1/160/0.5/60 | Piece Voice | Octave C2, Cutoff 160 Hz (was Gantry Rumble) |
| gantry | Stab (gantry-stab): saw C3 + sine C2 + noise, SVF 4000 Hz, ladder 500 Hz res 0.25, three short envelopes, drive, compressor, limiter | Gantry Stab (Pluck). The compressor and limiter stay in the sound, since they shape the hit. | its own values |
| gantry | Pads (gantry-pads): 2× saw C3 unison 5 detune 18 into a VCA, 400/300/0.9/700; the ladder at 140 Hz is a shared bus filter | inline (D14), as a patch-local composite if it stays grouped | |
| gantry | Keys (gantry-keys, played): saw C4 unison 2 | Piece Keys | Unison 2 |
| gantry | Riser (gantry-riser): noise into VCA | inline (D14) | |
| gantry | Drums (gantry-drums): kick tune 52 decay 300 drive 10 | Gantry Kit (kit) | |
| gantry | Mix (gantry-mix) | Becomes the piece's post FX, built from `kabl.glue-bus` and `kabl.space` | |
| laundromat | Octave bass: saw C2 unison 2, SVF 800 Hz, 1/140/0.5/50 | Piece Voice | Octave C2, Unison 2, Cutoff 800 Hz (was Laundromat Bass) |
| laundromat | Two stab lines: square C3 unison 2 detune 14, SVF 3000 Hz, 1/200/0.7/40 | Piece Voice, two references | Wave square, Detune 14, Cutoff 3000 Hz (was Laundromat Stab) |
| laundromat | Played: saw C4 unison 2 | Piece Keys | Unison 2 |
| laundromat | Drum Kit composite, kick tune 55 Hz decay 250 drive 8 | Drum Kit (kit) | Tune, Decay and Drive macros |
| lichen | Bass: saw C2, SVF 600 Hz, 2/160/0.5/60 | Piece Voice | Octave C2, Cutoff 600 Hz (was Lichen Bass) |
| lichen | Stab: square C5 pulse width 30, SVF 1200 Hz, 1/160/0.4/60 | Piece Voice | Wave square, Octave C5, Pulse width 30, Cutoff 1200 Hz (was Lichen Stab) |
| lichen | Pad: saw C3 unison 4, SVF 1000 Hz, 800/600/0.9/1500 | Piece Voice | Unison 4, Cutoff 1000 Hz, slow envelope (was Lichen Pad) |
| lichen | Random melody A: `random` into quantizer (stays in the piece) into saw unison 2, ladder 1500 Hz, 2/320/0/380 | Lichen Pluck (Pluck) | Wave saw, Unison 2, Cutoff 1500 Hz |
| lichen | Random melody B: `random` into quantizer (stays) into triangle, ladder 7000 Hz, 2/700/0/760 | Lichen Pluck | Wave triangle, Cutoff 7000 Hz, Decay 700 ms (was Lichen Tri) |
| lichen | Played: triangle C4 unison 2 | Piece Keys | Wave triangle |
| lichen | Drums: quieter (−16 to −22 dB), tom tune 180 decay 170 | Soft Kit (kit) | |
| pawn-shop | Sub: sine C2 into a VCA, 5/300/0.7/120 | inline (D14) | |
| pawn-shop | Three chord voices: saw C4 unison 2, SVF 1100 Hz, 8/500/0.4/300 | Piece Voice, three references | Octave C4, Cutoff 1100 Hz (was Pawn Chord) |
| pawn-shop | Played: saw | Piece Keys | defaults |
| pawn-shop | Vinyl noise | inline (D14) | |
| pawn-shop | Drum Kit, kick tune 55 decay 350 | Drum Kit (kit) | |
| roller-rink | Bass: saw C2 unison 2, SVF 900 Hz, 2/150/0.7/60 | Piece Voice | Octave C2, Cutoff 900 Hz (was Rink Bass) |
| roller-rink | Three chord voices: saw C4 unison 5 detune 18, SVF 3000 Hz, 80/400/0.8/500 | Piece Voice, three references | Unison 5, Detune 18, Cutoff 3000 Hz (was Rink Chord) |
| roller-rink | Arp: square C4, SVF 5000 Hz, 1/160/0.3/60 | Piece Voice | Wave square, Cutoff 5000 Hz (was Rink Arp) |
| roller-rink | Played: saw C4 unison 3 | Piece Keys | Unison 3 |
| roller-rink | Drum Kit, kick tune 52, snare decay 150 | Drum Kit (kit) | |
| spillway | Sub: sine C2 into a VCA, 3/200/0.8/80 | inline (D14) | |
| spillway | Reese: saw C3 unison 2 detune 2, SVF 500 Hz | Piece Voice | Detune 2, Cutoff 500 Hz (was Spillway Reese) |
| spillway | Pad: 2× saw C3 unison 4, SVF 1600 Hz, 400/300/0.9/700 | Piece Voice, two references | Unison 4, Cutoff 1600 Hz (was Spillway Pad) |
| spillway | Played: saw C4 unison 2 | Piece Keys | Unison 2 |
| spillway | Drum Kit, kick tune 52 decay 200 | Drum Kit (kit) | |

### 3.4 How many new sounds

Before D7 the plan needed about 57 new sounds: 18 from the grooves (Acid Line
Bass, Octave Bass, Sine Sub, 808 Glide, Reese Bass, Dock Bass, Saw Stab,
Square Stab, Chord Stab, Dub Stab, Talk Stab, Saw Arp, Tri Bell, Seventh
Chord, Soft Saw Pad, Dock Stab, Groove Saw and Groove Tri) and 39 from the
pieces, one per row. Up to 3 noise sounds came on top if D14 had made them
presets.

After D7 and D14 it needs **11**: 7 from the grooves (Groove Keys, Dual Osc,
Dual Osc Filtered, Glide Bass, Talk Stab, Acid Line Bass, Dock Stab) and 4
from the pieces (Piece Keys, Piece Voice, Lichen Pluck, Gantry Stab). The
count falls for three reasons:

- Parts with the same graph merged. Groove Saw, Groove Tri and Soft Saw Pad
  are Groove Keys. The nine piece Keys are Piece Keys. Octave Bass, Sine Sub,
  Tri Bell and Seventh Chord are Dual Osc. Reese Bass, Chord Stab, Dub Stab,
  Saw Arp and Balcony Bass are Dual Osc Filtered. Saw Stab and Square Stab
  split between those two, by whether the part has an SVF. 808 Glide is Glide
  Bass. 21 named piece sounds are Piece Voice, and Lichen Tri is Lichen
  Pluck.
- The trivially simple parts and the noise beds stay inline (D14): Dock Bass,
  Gantry Pad, Pawn Sub, Spillway Sub, the estuary drone (was Sine Drone), the
  dead-calm bell (was Sine Bell), the loading-dock played voice, and the
  risers and noise beds.
- The rest are sounds whose graph appears once (Talk Stab, Acid Line Bass,
  Dock Stab, Gantry Stab).

If each architecture is split by category ([Still open](#still-open)), the
count rises to about 19. Hits fall from 10 to 5 under the same rule
([section 4.6](#46-kits-and-hits-to-build)); the 7 kits stay.

### 3.5 Merge candidates against existing Sounds

These pairs are not settled by the graph rule, because each pair has an
existing Sound on at least one side. Each pair is decided by a full-mix A/B
check; if in doubt, both are kept (D8). Similarity here is judged on the
module graph only.

| Candidates | What matches | What differs |
|---|---|---|
| Loud Mouth, Vox Chop | Saw C4 unison 2 or 3 + square, formant, clock-synced LFO on the vowel, tempo delay | Vox Chop adds a clock.div gain envelope (chop). |
| Rail Yard, Steel Toe | Saw C4 unison 2 + square C3, ladder, drive, compressor, clock.div gain envelope, tempo delay | Amp 2/190/0.8/50 against 6/180/0.8/45 (same class). Filter envelope not compared. |
| Octave basses: Acid Rain, Cinder Block, Rail Yard, Steel Toe, Gutter, Tail Light, and the new Dual Osc | Saw plus a square one octave down, short attack, sustain above 0 | Unison count, extra layers (Gutter: a second square; Tail Light: saw C3), bitcrusher on Cinder Block and Gutter. |
| Dual Osc (sine settings), inline subs, Low Tide, Tar Pit | Sine-based sub | Dual Osc adds a square one octave down. Low Tide and Tar Pit add a triangle. |
| Piece Voice (sine bell settings), Glass Needle | Sine at C5 | Glass Needle adds a sine an octave up; the bells have long decay and no sustain. |
| The 16 FM presets (`fm6`): Boxwood, Brass Filament, Cellar Door, Cold Cut, Dry Creek, Glass Elevator, Gossamer, Hand Bell, Linoleum, Pulpit, Rain Gutter, Rosewood, Snowmelt, Tin Roof, Velvet Tine, Willow | Same FM engine | Operator settings were not compared, so no merge is proposed on the graph alone. |

## 4. Kits

Surge and Vital have no kit, so this is new ground. The kit has to replace
the drum voices that every Groove and Piece builds inline today, either
through `kabl.drum-kit` or with their own `drum.grid` plus `drum.*` modules.
It must also play from a keyboard or a piano roll.

### 4.1 Slots

A kit is a list of slots. The list is extensible: a kit starts with the slots
it needs, and **Add slot** appends one. Each slot holds:

| Field | Meaning | Default |
|---|---|---|
| Hit | A reference to a Percussion hit preset (id, hash and stored knob values; see 5.1) | (empty) |
| Note | The MIDI note that fires the slot. Several slots may share a note to layer hits. | From the note map (4.2) |
| Level | dB, −60 to +6 | 0 |
| Pan | −1 (left) to +1 (right). Hits are mono, so pan is a constant-power pan. | See below |
| Tune | Semitones, −24 to +24, added to the hit's own tune | 0 |
| Choke | Group 0 to 8. 0 means none. | 0, hats 1 |
| Mute / Solo | Per slot | off |
| Velocity | Passed to the hit's velocity and accent inputs. A per-slot velocity curve is not in v1. | on |

Default pans, as drawn in the kit mockup: kick 0 (centre), snare −0.10
(L10), clap +0.10 (R10), hats +0.25 (R25), toms −0.20 (L20), and every other
slot 0. No drum voice in today's presets has a pan, so these are proposed
starting points. A factory kit may set its own.

The kit's output is the stereo sum of its slots. Each slot also has its own
mono output port, so a kick can key a sidechain compressor (as the
`Kick (sidechain)` port of `kabl.drum-kit` does today), or a slot can go to
its own FX.

### 4.2 MIDI note map

Every kit uses the General MIDI drum map (D5). It is what every DAW piano
roll, drum pad and MIDI file already uses.

| Note | Name | Slot | Choke |
|---|---|---|---|
| 36 (C1) | Kick | Kick | 0 |
| 37 | Side stick / rim | Rim | 0 |
| 38 | Snare | Snare | 0 |
| 39 | Clap | Clap | 0 |
| 40 | Snare 2 / snap | Snap | 0 |
| 41, 43, 45 | Low, low-mid, mid tom | Tom ×3 | 0 |
| 42 | Closed hat | Hat | 1 |
| 44 | Pedal hat | Hat (pedal) | 1 |
| 46 | Open hat | Hat (open) | 1 |
| 47, 48, 50 | High-mid, high tom | Tom ×3 | 0 |
| 49 | Crash | Cymbal | 2 |
| 51 | Ride | Ride | 0 |
| 54 | Tambourine / shaker | Shaker | 0 |
| 56 | Cowbell | Cowbell | 0 |

A kit fills only the notes it has slots for. Notes with no slot are silent.

### 4.3 Choke

When a slot in group *g* fires, every other playing slot in group *g* fades
out over 5 ms. Group 0 never chokes. This is the classic open-hat cut, and it
works across hit presets.

The hat has two paths, and both are allowed:

- **One slot.** The Hat hit uses the `drum.hat` module, which already has
  separate closed and open gate inputs, with a Closed hit cutting an Open one
  inside the module. The hit preset maps the mod wheel to the closed/open
  choice and to `open_ms`. The kit gives that slot notes 42, 44 and 46, and
  the slot picks closed, pedal or open from the note.
- **Separate slots.** Three hat slots in choke group 1. This is needed only
  when the closed and open hats are different hit presets.

### 4.4 Sequencer input

A Loop or Piece drives a kit in one of two ways:

- **Notes.** A `seq` or piano roll sends MIDI notes to the kit's Notes input.
  The note map routes them to slots.
- **Gates.** `drum.grid` outputs one gate per row (kick, snare, clap, chat,
  ohat, tom). The kit has one gate input per slot, so a grid row cables
  straight to a slot. Velocity and accent come along when the grid sends them.

Today every Groove uses `drum.grid`. Loading Dock is the exception: three
`seq` modules drive the kick, clap and open hat directly. So the gate inputs
let those patterns move over unchanged.

### 4.5 In the rack and in the Sounds browser

**In the rack** a kit is one card, like a composite card (mockup: [kit in the
rack](organisation/kit-in-rack.svg)):

- The header shows "Kit" and the kit's name.
- Below it is one row per slot: note, hit name (a reference chip), level, pan,
  tune, choke, and mute/solo.
- The kit macros run along the top, such as Tune, Decay, Drive and Tone.
- Ports: Notes in, one gate in per slot, Out (stereo), and one Out per slot.
- Clicking a hit chip opens the hit preset read-only. **Make local** turns a
  slot into an editable user hit (see 5.1).

**In the Sounds browser** both kits and hits sit on the Percussion shelf
(mockup: [browser shelves](organisation/browser-shelves.svg)). Two filter
chips, **Kits** and **Hits**, split them. A kit row shows its slot count and
the first hit names. Auditioning a kit plays notes 36, 38 and 42 in turn
through the browser's preview. That is a browser feature, not a sequencer
inside the kit. Dragging a kit into a patch adds the kit card. Dragging a hit
adds a one-slot kit.

### 4.6 Kits and hits to build

Hits come from the drum params in today's presets. Every drum voice is gate
triggered and takes velocity and accent. The groove kits are nearly identical:
snare decay 220 ms, clap −9 dB, hat −10 to −12 dB and tom −6 dB, untuned. The
only differences are kick decay (160 to 330 ms) and kick drive (3 to 8).

Under D7 a hit covers its variants through its knobs, so every kick in
today's presets is one **Kick** hit with different stored values, and the
Heartbeat Tom is the **Tom** hit with tune 90 and decay 600. A slot's
reference stores the hit's knob values (5.1). A kit is still its own preset:
it is the named, browsable set of slots, levels and stored hit values.

| Hit (Percussion) | Built from | Variants it covers (stored knob values) | Used by |
|---|---|---|---|
| Kick | `drum.kick`. Knobs: Tune, Decay, Drive. | Groove (decay 160–330 ms, drive 3–8), Deep (decay 500, drive 0), Tuned (`kabl.drum-kit` defaults, tune 52–55 Hz), Gantry (tune 52, decay 300, drive 10), Dock (tune 50, decay 300, drive 10), Impact (tune 40, decay 1800) | every kit |
| Snare | `drum.snare`. Knob: Decay (70, 130, 150, 180, 200, 220 and 240 ms appear). | | all kits but Impact and Dock |
| Clap | `drum.clap` | | all kits but Impact |
| Hat | `drum.hat`, mod wheel closed/open (4.3) | | all kits but Impact |
| Tom | `drum.tom`. Knobs: Tune, Decay. | Untuned in grooves; 110, 120 and 180 Hz in pieces; Heartbeat (tune 90, decay 600) | all kits but Dock |
| Rim, Snap, Cymbal, Ride, Shaker, Cowbell | `drum.rim`, `drum.snap`, `drum.cymbal`, `drum.ride`, `drum.shaker`, `drum.cowbell` (D9). The modules exist; their hits are still to be made. | | none yet; they fill the note map once their hits are made |

Before D7 this list had 10 hits (Groove, Deep, Tuned, Gantry and Impact Kick,
Snare, Clap, Hat, Tom, Heartbeat Tom). Now it has 5.

| Kit | Slots (hit and its stored values) | Replaces |
|---|---|---|
| Groove Kit | Kick (Decay and Drive macros), Snare, Clap, Hat, Tom | the `drum.grid` voices of 13 grooves |
| Still Kit | Kick (decay 500, drive 0), Snare, Clap, Hat (−2 dB), Tom | still-water |
| Soft Kit | Kick (tune 55, decay 260, drive 8, −10 dB), Snare (decay 180, −20 dB), Clap (−16 dB), Hat (−22 dB), Tom (tune 180, decay 170, −20 dB) | lichen |
| Drum Kit | Kick (Tune macro), Snare, Clap, Hat, Tom, with a Bus Tone macro | `kabl.drum-kit` in balcony, laundromat, pawn-shop, roller-rink, spillway |
| Gantry Kit | Kick (tune 52, decay 300, drive 10), Snare, Clap, Hat, Tom | gantry-drums |
| Impact Kit | Kick (tune 40, decay 1800), Tom (tune 90, decay 600). The dead-calm `drum.grid` has steps only on its kick row (row 1) and tom row (row 6), so only these two slots sound. | dead-calm |
| Dock Kit | Kick (tune 50, decay 300, drive 10), Clap, Hat. The loading-dock kick leaves tune at the module default of 50 Hz (`crates/modules/src/builtins/drums.rs`). | loading-dock |

## 5. References, loops, freezing and migration

### 5.1 How a Loop or Piece references a factory preset

A part in a Loop or Piece stores a reference, not a copy (mockup: [piece
parts](organisation/piece-parts.svg)). This is a new on-disk shape in
`checkpoint.json`, so its exact schema is a later slice reviewed on its own.
It holds:

| Field | Example | Why |
|---|---|---|
| Preset id | `factory:bass/dual-osc` or `user:<path>` | Which preset to load |
| Content hash | SHA-256 of the preset's `checkpoint.json` | Detects a changed preset. There is no version number: factory presets are edited in place (D4, 5.3). |
| Name at save time | `Dual Osc` | Shown when the file has disappeared |
| Knob and macro values | `{wave1: saw, octave: C2, unison: 2, m1: 0.4}` | The part's settings (D7). One sound covers its variants through its knobs and macros, and the reference stores the values its part uses. Only the knobs and macros the sound exposes can be stored, so a part cannot drift from its sound in hidden ways. |
| Transpose, level, pan | `-24 st`, `-3 dB`, `0` | Placement in the mix. Level also carries a part's old trailing gain (3.1). |
| FX mode | `full` (default) or `dry` | Whether the sound's FX partition plays inside the Loop or Piece (D2, 5.1.1) |

Ports: a referenced sound appears in the rack as one card with its knobs and
macros, a Notes/MIDI input and a stereo Out, so sequencers cable to it as they
cable to `midi.in` today.

**When the file disappeared outside the app** (a user preset file deleted or
moved on disk, or a renamed id): the part loads as a silent placeholder card
that shows the stored name and a "missing sound" badge. The patch still opens,
sequences still run, and nothing else changes. The user can pick a
replacement, and the stored values are kept where the knob and macro names
match. No fallback copy of the sound is embedded (D3). Deleting inside the app
never leaves a placeholder; it goes through the prompt in 5.1.2.

**When the preset changed** (the hash differs): before v1, the part loads the
changed preset and the rack shows a "changed since saved" mark until the patch
is saved again. After v1, a factory sound changes only through the re-check
flow in 5.3, whose PR updates the stored hash in every factory dependant, so at
load this only happens with user presets.

**Edit from inside a piece:** a referenced sound is read-only in the piece.
**Make local** copies it to a user preset and repoints the reference to that
copy. That keeps the rule "no copies of factory sounds inside a piece" and
still lets a user tweak.

#### 5.1.1 The FX partition (D2)

A Sound's effects (reverb, delay, chorus and the like) form a separate,
marked **FX partition**, like the FX page of a hardware synth. A reference's
FX mode bypasses that partition or not.

- **What it is.** A set of modules in the Sound, marked as FX in the sound's
  file. It is the end of the sound's signal path: it has exactly one entry
  point, the **dry point**, where the sound's voice signal enters it, and the
  partition's output is what feeds the sound's out. Modulation (an LFO, a
  macro, the tempo input) may cable into partition modules from outside it.
  Audio may not leave the partition except to the out.
- **What it is not.** The partition only marks the output FX section. FX
  modules stay usable anywhere in a graph: a delay inside a voice (before the
  dry point) is part of the voice and plays in both modes.
- **Check.** A test checks every factory Sound with a partition: one dry
  point, no audio cable from a partition module to a module outside it other
  than the out. A Sound with no FX needs no partition.
- **Full mode** (the default) plays the sound as it is.
- **Dry mode** sends the dry point straight to the out. A mono dry point is
  sent to both sides. Partition modules are not processed in dry mode, so
  their tails stop when the mode is switched.
- **In the rack.** The reference card has a Full / Dry toggle. It is greyed
  out for a sound with no partition. Opening the sound read-only shows the
  partition as its own FX page.
- **Who marks it.** Each factory Sound's partition is marked in the tag and
  description pass (5.4 step 9), together with a check that full mode still
  renders the same as before.

The usual use is a Piece that has its own reverb and delay as post FX: its
references set `dry` so the sound's own reverb does not stack on the piece's.

#### 5.1.2 Deleting a preset that is in use (D3)

Deleting a user preset always asks first, because its file is removed for good.
When a Loop, Piece or Kit uses the preset, one prompt lists everything that
would lose it. It reads the dependants from the same "Used by" map as the
browser (5.3), from the files as they are on disk at that moment.

- The prompt has one row per dependant, direct ones first, saying "<X> is used
  in <Y>", where X is the preset's name and Y the dependant's name and kind
  (for example "Dual Osc is used in Rope Walk (Loop)"). An indirect dependant's
  row names the listed preset it uses ("Rope Walk is used in Long Set
  (Piece)").
- **Cancel** deletes nothing.
- **Delete all** deletes X and every listed dependant, each before what it
  uses, X last.
- **Edit**, one per row, deletes nothing and opens that dependant, so the user
  can repoint or Make local the part first, then delete X again.
- A preset with no dependants gets a plain confirmation, **Delete** or
  **Cancel**.
- While the open patch has a part on a listed preset, saved or not, the prompt
  offers no delete and says so.
- Saved user composites with a part on a listed preset, and user files that
  can't be read, are named in the prompt. They do not block the delete.
- No fallback copy is written anywhere, and no placeholder is left: after
  this prompt no preset in the library points at a deleted one. The silent
  placeholder in 5.1 exists only for what the prompt cannot reach: files that
  disappear outside the app, patches saved outside the library, DAW projects,
  and composites saved with a part on the deleted preset.

### 5.2 Loops and Pieces

See [1.1](#11-how-a-loop-differs-from-a-piece). Both reference sounds and
kits the same way, and both may hold macros and post FX. Completeness
separates them (D12): a Piece is a whole, full song with an arrangement, cues
and sections; a Loop is a bare idea with none of those and is not a song. The
number of patterns does not decide it. Loops get the new category **Loops**,
which replaces Groove. `CATEGORIES` and `SHELVES` change in the same slice as the first
rebuilt Loop.

### 5.3 Freezing and the dependency check

From v1, a factory sound, hit or kit changes only through the flow below: any
change re-checks every Loop, Piece and Kit that uses it. To find and check
every dependant:

1. **Dependency index.** A test walks every factory Loop and Piece, reads
   each reference, and builds the map from sound to dependants. The browser's
   "Used by" line (section 6) reads the same map at runtime, so no file has to
   be kept in sync by hand.
2. **Hash lock.** The same test recomputes the hash of each referenced
   factory preset and compares it with the hash stored in every reference.
   If a sound changes, the test fails and names every Loop, Piece and Kit that
   uses it. To make it pass, each dependant has its stored hash updated, so
   the PR that changes a sound must touch every dependant. That makes the
   re-check visible in review.
3. **Re-check.** For each dependant named by the test: render it offline
   before and after, compare as in 5.4, and give Kosta a full-mix A/B of each.
   No isolated-part clips.

A post-v1 change edits the preset file in place (D4). There are no version
files and no version field in a reference. The hash test forces the re-check
of every dependant in the same PR, so no dependant is left on an unchecked
sound.

### 5.4 Migration order and checks

Each step is its own slice. Steps 1 and 2 are code. Steps 3 to 9 are preset
work. Step 10 is code that can run at any time.

1. **Reference part and kit in code.** The reference card with stored knob
   and macro values, the kit card, the FX partition and dry mode (5.1.1), the
   delete prompt (5.1.2), the missing-file placeholder, Make local, the
   changed mark, patch-local composites shown as local (D14), the Loops
   category and shelf, the Examples section and the New patch template (7),
   and the dependency and hash test (5.3).
2. **Tempo input module** (D1). Then the 10 clock Sounds (section 2) move
   from their `clock` to it, each checked with the render, null test and A/B below.
3. **Hits and kits** (4.6), built from the current drum params.
4. **Identity pieces first: Laundromat, then Balcony.** Build the sounds they
   use (3.1, 3.3), rebuild each piece from references, and check it (below).
   These set the pattern for the rest.
5. **Gantry and Lichen.** They hold the song-local and bank composites that
   started this.
6. **The other pieces:** Dead Calm, Estuary, Pawn Shop, Roller Rink, Spillway,
   and Loading Dock (a Piece unless Still open item 3 says otherwise).
7. **Grooves to Loops**, with the groove sounds (3.2). After this step no
   factory patch uses `kabl.drum-kit`, `kabl.sequenced-part` or
   `kabl.sequenced-part-sub`, and they leave the bank (D6).
8. **Merges** among existing Sounds (3.5), each only after a full-mix A/B;
   if in doubt, both stay (D8).
9. **Tags, descriptions and FX partitions pass** (section 6, 5.1.1), then
   freeze for v1.
10. **New `drum.*` modules** for rim, snap, shaker, cymbal, ride and cowbell
    (D9). Their kit slots and note-map entries fill only after the module
    exists.

**How each rebuilt Loop or Piece is checked:**

- **Render** the old and new versions offline at the same tempo, for the same
  bars, through each cue, with seeds fixed for `random` and noise.
- **Null test** where the render is sample-deterministic. The target is a
  residual at or below −60 dBFS. A residual above that is reported, not
  hidden.
- **Measurements** where it is not deterministic, or the null fails because of
  an intended change: integrated loudness within 0.5 LU, true peak within
  0.5 dB, and energy in octave bands per section within 1 dB.
- **Kosta** gets one full-mix A/B per piece (old, new), as absolute paths.
  The piece passes when he accepts it.
- **Structure check**, part of the test in 5.3: the rebuilt Loop or Piece
  holds no copy of a factory sound, and any inline voice or patch-local
  composite is within D14's allowance.

## 6. Tags and descriptions

### 6.1 What is wrong today

There are 150 distinct tags across the 100 presets. Many are used once.
Several are the same idea spelled twice: `hip-hop` and `hip hop`, `stab` and
`stabs`, `metal` and `metallic`, `bitcrushed` and `crushed`. Tempo is a tag
(`124bpm`). `sequenced`, `cues` and `drums` are tags, but each can be worked
out from the file.

### 6.2 Vocabulary

Tags come from closed lists, one list per axis. A test fails on a tag that is
not in a list.

| Axis | Values | Applies to |
|---|---|---|
| Voice | mono, poly, legato | Sounds |
| Character | warm, bright, dark, soft, hard, clean, dirty, wide, metallic, hollow, airy, glassy, vocal, evolving, plucky, punchy, detuned, crushed | Sounds, hits |
| Genre | house, techno, dub, ambient, hip-hop, lo-fi, disco, electro, acid, cinematic, pop, drum-and-bass | Loops, Pieces, and Sounds where clear |
| Mood | calm, tense, bright, dark, warm, melancholy, driving | Loops, Pieces |
| Signature | signature | Kosta's picks only |

The vocabulary is a first draft built from the tags in use. Kosta edits the
lists once, then they are fixed. Kind, category, tempo, has-cues and has-drums
are fields, not tags. The browser shows them from the file, so they cannot
disagree with it. The tempo moves to a `bpm` field in `sound.toml` for Loops
and Pieces.

### 6.3 Descriptions

- One or two sentences, at most 160 characters.
- They say what it is and what the main macros do. Example: "Saw and
  octave-down square. Decay shortens it, Detune widens it."
- Loops and Pieces also name their sounds, which the browser adds
  automatically from the references.
- **Who writes them:** the builder of each migration slice writes the tags and
  description with the preset. Kosta approves them in the PR review. Factory
  text is frozen with the preset at v1.

### 6.4 What the browser shows

There are no preset images (D10). A composite may get its own background art
later; that is outside this document.

| Where | Shows |
|---|---|
| Shelves | Two groups. **Sounds**: Bass, Lead, Keys, Pad, Pluck, Strings, Wind, Voice, FX and Percussion. **Sequenced**: Loops and Pieces. Empty shelves are hidden. |
| List row | Play button, name, kind badge (Hit, Kit, Loop, Piece; none for a plain Sound), macro names, up to 3 tags, star. |
| Detail view | Description, all tags, and fields such as tempo and cue count. A Sound shows **Used by**, listing the Loops and Pieces that reference it. A Loop or Piece shows **Uses**, listing its sounds and kit, each clickable. |
| Filters | Factory, User, Favourites, the axis lists, and Kits or Hits on the Percussion shelf. |

Mockup: [browser shelves](organisation/browser-shelves.svg).

## 7. Patches outside `patches/presets`

The library loads all of `patches/` as factory (`find_factory_dir` resolves
`patches`), so 48 more patches outside `patches/presets` appear in the browser
today. Their categories, from their `sound.toml` files:

| Category | Count | Where |
|---|---|---|
| Basic | 1 | init-keyboard |
| Bass | 4 | palette/bass, palette/keyboard-bass, sound-engines/demos/imported-morph, sound-engines/demos/rust-bass |
| Keys | 7 | palette/keys, sound-engines/demos (arp-cable, arp-chord, dx-keys, glass-bells, iron-bell, tine-keys) |
| Lead | 4 | expressive/lead, palette/lead, sound-engines/demos (live-voice, robot-voice) |
| Pad | 5 | palette/pad, palette/progression, sound-engines/demos (rising-pad, stepped-sweep, vowel-drift) |
| Percussion | 1 | palette/perc |
| Piece | 13 | composition, cue-macros, echo, functional-cables (4), grid-cues, interlocking, macros-eight, performance, sequence, sound-palette |
| Sequence | 6 | sound-engines/demos (clock-logic, four-floor, pump, ratchet-roll, scale-walk, swing-seq) |
| Strings | 1 | palette/strings |
| Study | 5 | crowded, expressive/split, recipes/filter-movement, recipes/pluck-to-pad, reference |
| Wind | 1 | palette/breath |

"Sequence" is not one of the `CATEGORIES` values (which has "Sequences"), so
those 6 fall outside every category today.

Homes, as decided in D13:

- **Study** (5), the engine and palette demos filed under sound categories
  (23: 13 in `sound-engines/demos`, 9 in `palette`, and `expressive/lead`), the
  6 "Sequence" demos (also in `sound-engines/demos`) and the feature demos
  filed as **Piece** (13) all become **Examples** (47 in all). That is a separate browser section,
  outside the Sounds and Sequenced shelves. They teach features; they are not
  factory sounds or tracks.
- **Basic** (`init-keyboard`) becomes the **New patch** template. It is not a
  preset.
- **Performances** and **Sounds**/**Sequences** (the meta-categories) hold
  nothing and are replaced by kinds, so they are dropped.
- Any example good enough to be a factory sound is promoted into
  `patches/presets` by its own slice and joins the audit.

## 8. Decisions (decided 2026-12-19)

Kosta answered each question on 2026-12-19. The sections above follow these
answers.

**D1. The 10 clock Sounds.** (a) A read-only tempo input module replaces the
`clock` in all 10 (section 2). It reads the tempo and cannot set it. The
module is code work and comes before those presets change (5.4 step 2).

**D2. A referenced Sound's own effects inside a piece.** (b) Per-reference dry
mode. A Sound's effects (reverb, delay, chorus and so on) form a separate,
marked FX partition, like a synth's FX page. Dry mode bypasses that
partition. FX modules stay usable anywhere in a graph; the partition only
marks the output FX section. Specified in 5.1.1.

**D3. Deleting a sound that is in use.** Deleting a sound used by a Loop,
Piece or Kit asks once: one prompt lists every direct and indirect dependant
as "<X> is used in <Y>", with **Cancel**, **Delete all** and an **Edit** per
dependant (extended on 2026-12-21 from one dependant and "Delete both"). The
silent named placeholder stays only for files that disappeared outside the
app and for what the prompt cannot reach. No fallback copies. Specified in
5.1 and 5.1.2.

**D4. How a factory sound changes after v1.** (a) Edit in place. The hash test
forces a re-check of every dependant in the same PR (5.3). References carry no
version.

**D5. Kit note map.** (a) The General MIDI drum map (4.2).

**D6. The bank composites `kabl.drum-kit`, `kabl.sequenced-part` and
`kabl.sequenced-part-sub`.** (a) Retired. Kits replace `kabl.drum-kit`, and a
`seq` plus a referenced sound replaces the sequenced parts. They leave the
bank once no factory patch uses them (5.4 step 7).

**D7. Merging parts.** A Sound or composite may cover variants through its
knobs and macros, and a reference stores its knob and macro values. Parts
whose module graph is the same are merged into one sound, with the
differences exposed as knobs or macros; a part stays separate only where the
architecture truly differs. This applies to groove and piece parts alike, and
every Loop and Piece must still sound the same. The rule and its judgement
calls are in 3.1, the mapping in 3.2 and 3.3, and the count (about 57 new
sounds before, 11 now) in 3.4. The same rule takes the hits from 10 to 5
(4.6).

**D8. Merging existing Sounds** (3.5). Each pair is decided by a full-mix
A/B. If in doubt, both are kept.

**D9. Hits with no drum module** (rim, snap, shaker, cymbal, ride, cowbell).
(b) New `drum.*` modules for each, which is code work. Those slots fill only
after their module exists (5.4 step 10).

**D10. Images in the browser.** No images now, and no plan to generate
any. A composite's own background art may come later and is out
of scope here.

**D11. Names for the new sounds.** House style (place and object names, like
Rail Yard) for shared sounds. Descriptive names for piece-specific parts, so
their origin stays obvious. Reusable composites get somewhat more descriptive
names than sounds. The working names in section 3 are replaced in the tag
pass.

**D12. Loop or Piece.** The line is completeness. A Piece is a whole, full
song. A Loop is barer and is not a song: no arrangement, no cues, no
sections. The number of patterns is not the definition (1.1, 5.2).

**D13. Patches outside `patches/presets`.** (a) The 47 demos move to an
**Examples** section of the browser, and `init-keyboard` becomes the New
patch template (section 7).

**D14. What may stay inline.** (a) Inline means one oscillator or noise
source, one envelope and one VCA, with no filter of its own, so the noise
risers, the vinyl and sea noise and the sine subs stay inline (3.2, 3.3). A
truly reusable FX chain may become a bank composite; one that is not must not
be a standalone bank composite. Patch-local composites are fine in factory
Loops and Pieces for simple or non-reusable parts, but they are treated and
shown as local, never in the bank palette.

## 9. Mockups

All three are **drawn (SVG), not captures**. They show layout and content,
not final styling.

- [browser-shelves.svg](organisation/browser-shelves.svg): the Sounds and
  Sequenced shelf groups, the Percussion shelf with Kits and Hits filters, and
  a detail view with "Used by".
- [kit-in-rack.svg](organisation/kit-in-rack.svg): the Groove Kit as one rack
  card with slots, note map, pan, choke and ports.
- [piece-parts.svg](organisation/piece-parts.svg): Laundromat rebuilt, with
  its parts as reference cards driven by sequencers, each storing its knob
  values and FX mode, the kit, and post FX.

## Still open

The answers raised three questions that the doc cannot settle alone.

1. **Category of a sound that spans several.** Under D7, Piece Voice covers
   basses, pads, plucks and bells, and Dual Osc covers basses, stabs and a
   bell. A preset has one category, so it sits on one shelf.
   - (a) One preset per architecture: 11 new sounds. Each shows on one shelf
     only; a pad built from Piece Voice is found under Pad only if Pad is its
     category.
   - (b) One preset per architecture and category, with the same graph and
     different default knob values: about 19 new sounds (Groove Keys 2, Dual
     Osc 3, Dual Osc Filtered 3, Piece Voice 4, the other seven 1 each). Every
     shelf shows the sounds a user looks for there, at the cost of presets
     that share a graph.
   - *Recommendation:* (b). The browser is organised by shelf, and a bass
     shelf without the piece basses would hide them.
2. **The delete prompt with several dependants.** Decided on 2026-12-21: one
   prompt lists every dependant, direct and indirect, with Cancel, Delete all
   and an Edit button per dependant. Specified in 5.1.2.
3. **Loading Dock.** It has 5 cues, so it cannot be a Loop as it stands. By
   D12 it is a Piece only if it is a whole song.
   - (a) It is a whole song: it stays a Piece and keeps its cues.
   - (b) It is a bare groove: it becomes a Loop and its cues are removed.
   - *Recommendation:* (a), confirmed by Kosta listening to it, since
     completeness is his judgement.
