# Factory preset organisation

Status: design for review (2026-12-19). No code and no preset changes. Kosta
approves or changes this document. After that, the migration runs as separate
slices.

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
6. [Tags, descriptions and images](#6-tags-descriptions-and-images)
7. [Patches outside `patches/presets`](#7-patches-outside-patchespresets)
8. [Decisions for Kosta](#8-decisions-for-kosta)
9. [Mockups](#9-mockups)

## 1. Kinds

There are six kinds. A kind is what a preset *is*. A category is the shelf it
sits on in the browser.

| Kind | What it is | May contain | May not contain | Browser categories |
|---|---|---|---|---|
| Sound | One playable instrument. It takes MIDI and macros and makes sound. | `midi.in`, oscillators, filters, envelopes, LFOs, its own FX tail (delay, reverb, chorus), up to 8 macros, factory composites that are building blocks. | A sequencer (`seq`, `drum.grid`, `random` used as a note source), a clock (any `clock` or `clock.div` module), cues, other presets by reference. It never makes sound without MIDI input. | Bass, Lead, Keys, Pad, Pluck, Strings, Wind, Voice, FX |
| Percussion hit | A Sound that is one drum hit: kick, snare, clap, rim, snap, hat, tom, cymbal, shaker and so on. One MIDI note fires it. Velocity sets level and accent. A hat may use the mod wheel to move from closed to open. | One `drum.*` voice, or a small graph of oscillator, noise, filter and envelope for hits with no module (D9). Its own short FX (drive, EQ). Macros. | Everything a Sound may not contain. More than one hit (that is a kit). | Percussion (filter: Hits) |
| Kit | One structure that plays several hits from MIDI notes. It has slots. Each slot holds a reference to a hit, a note, a level, a pan and a choke group. See [section 4](#4-kits). | Slots (references to hits), the note map, per-slot level, pan, tune and choke, one optional bus FX (glue, tone). Macros that move several slots (Tune, Decay, Drive, Tone). | A sequencer, clock or cues. Inline drum voices (a hit is always a reference). | Percussion (filter: Kits) |
| Loop | A short sequenced pattern that repeats and is meant to be played over. It has no arrangement. | Sequencers and a clock, references to sounds and to one kit, macros, post FX (echo, delay, reverb, room, chop, bus compression and drive). One trivially simple inline voice (D14). A played part on `midi.in` that references a sound. | Cues, sections or scenes. Inline copies of sounds. Song-local composites. | Loops |
| Piece | A whole track. Sequencers, macros, cues and post FX arrange sound into sections. | Everything a Loop may contain, plus cues (`cue` modules and cue pads) and sections. | Inline copies of sounds or kits. Song-local composites. | Pieces |
| Composite | A reusable building block that is not a whole sound: an FX chain, a send bus, an oscillator stack, an envelope helper. It lives in the composite bank (`composites/<name>/vN.json`), not in the preset library. | Any modules, with named ports and controls. | A whole playable sound (that is a Sound preset). A part cut out of one song. A sequencer bundled with a voice (that is a part of a Loop or Piece). | Not a preset. It is shown in the module palette's composite bank. |

Rules that follow from the table:

- A Sound, hit or Kit has `sequence = false`. A Loop or Piece has
  `sequence = true`. The `Meta.sequence` flag stays and is set from the kind.
  The 10 Sounds that contain a clock today (section 2) have `sequence = true`.
  When their clock is removed (D1 says how), their flag becomes `false`.
- A Loop or Piece never stores a copy of a sound. It stores a reference
  ([section 5.1](#51-how-a-loop-or-piece-references-a-factory-preset)). The only
  exception is a trivially simple voice (D14).
- The factory composite bank keeps its building blocks: `kabl.amp-env`,
  `kabl.analog-voice`, `kabl.dual-osc`, `kabl.glue-bus`, `kabl.space`,
  `kabl.stereo-sum` and `kabl.tone-stage`. Under these rules,
  `kabl.drum-kit`, `kabl.sequenced-part` and `kabl.sequenced-part-sub` bundle
  a sequencer with whole sounds. They are parts, not building blocks (D6).

### 1.1 How a Loop differs from a Piece

| | Loop | Piece |
|---|---|---|
| Length | One pattern of 1 to 8 bars that repeats. | Sections that change over time. |
| Cues and sections | None. | Yes. Cue pads and `cue` modules switch sections. |
| What the player does | Plays over it on `midi.in`, rides the macros. | Performs it: fires cues, rides macros, plays over it. |
| Typical use | A backing groove to jam on, a starting point for a piece. | A finished track, as with Laundromat and Balcony. |
| Moving between them | Adding a cue makes a Loop a Piece. The browser then moves it to Pieces. | Removing every cue makes it a Loop. |

The test is mechanical: a sequenced preset with a `cue` module or cue pads is
a Piece. Without either, it is a Loop. Today `loading-dock` is the only Groove
with cues (5 `cue` modules), so it becomes a Piece.

## 2. Audit of all 100 presets

Every directory in `patches/presets/` has one row. Columns: directory, name
(from `sound.toml`), current category, proposed kind, proposed category, and
action.

Actions:

- **Keep** means the preset stays as it is, apart from the tag and description
  pass in [section 6](#6-tags-descriptions-and-images).
- **Rebuild** means the preset is rebuilt from references, as mapped in
  [section 3](#3-sound-parts-of-every-groove-and-piece).
- **Merge?** points to a merge candidate in [section 3.4](#34-merge-candidates).
- **Clock** means the preset contains a `clock` module but no sequencer. A
  Sound may not contain a clock, so the clock is removed; D1 asks how.

| Preset | Name | Current | Kind | Proposed category | Action |
|---|---|---|---|---|---|
| `acid-line` | Acid Line | Groove | Loop | Loops | Rebuild. Sounds: Acid Line Bass (new), Groove Saw (new). Kit: Groove Kit. |
| `acid-rain` | Acid Rain | Bass | Sound | Bass | Keep. Merge? Same oscillator graph as the Octave Bass group (3.4). |
| `afterglow` | Afterglow | Lead | Sound | Lead | Keep. Clock: the clock gates a gain envelope and the delay; an LFO moves fine tune. |
| `automaton` | Automaton | Voice | Sound | Voice | Keep. |
| `balcony` | Balcony | Piece | Piece | Pieces | Rebuild. 9 bank composites become references. Identity piece: rebuild second. |
| `boxwood` | Boxwood | Pluck | Sound | Pluck | Keep. |
| `brass-filament` | Brass Filament | Keys | Sound | Keys | Keep. |
| `brick-dust` | Brick Dust | Groove | Loop | Loops | Rebuild. Sounds: Octave Bass (new), Groove Saw (new). Kit: Groove Kit. Bus bitcrusher stays as post FX. |
| `cellar-door` | Cellar Door | Keys | Sound | Keys | Keep. |
| `chandelier` | Chandelier | FX | Sound | FX | Keep. |
| `checkerboard` | Checkerboard | Keys | Sound | Keys | Keep. |
| `cinder-block` | Cinder Block | Bass | Sound | Bass | Keep. Merge? Octave Bass group. |
| `cold-cut` | Cold Cut | Pluck | Sound | Pluck | Keep. |
| `concrete-cloud` | Concrete Cloud | Pad | Sound | Pad | Keep. |
| `copper-mile` | Copper Mile | Groove | Loop | Loops | Rebuild. Sounds: Octave Bass, Saw Stab (new), Groove Saw. Kit: Groove Kit. Bus phaser stays. |
| `copper-wire` | Copper Wire | Bass | Sound | Bass | Keep. |
| `corduroy` | Corduroy | Keys | Sound | Keys | Keep. |
| `corner-store` | Corner Store | Groove | Loop | Loops | Rebuild. Sounds: Octave Bass, Square Stab (new), Groove Saw. Kit: Groove Kit. 5 bank composites become references. |
| `cotton-mill` | Cotton Mill | Pad | Sound | Pad | Keep. |
| `dead-calm` | Dead Calm | Piece | Piece | Pieces | Rebuild. Sounds: 5 new. Kit: Impact Kit (new). Noise riser: D14. |
| `deep-field` | Deep Field | Pad | Sound | Pad | Keep. |
| `depth-charge` | Depth Charge | FX | Sound | FX | Keep. |
| `dry-cleaner` | Dry Cleaner | Pad | Sound | Pad | Keep. |
| `dry-creek` | Dry Creek | Pluck | Sound | Pluck | Keep. |
| `dune-buggy` | Dune Buggy | Groove | Loop | Loops | Rebuild. Sounds: Sine Sub (new), Chord Stab (new), Groove Saw. Kit: Groove Kit. |
| `estuary` | Estuary | Piece | Piece | Pieces | Rebuild. Sounds: 6 new. No kit. Sea noise: D14. |
| `fault-line` | Fault Line | Groove | Loop | Loops | Rebuild. Sounds: Reese Bass (new), Groove Saw. Kit: Groove Kit. |
| `fire-escape` | Fire Escape | Lead | Sound | Lead | Keep. |
| `fog-bank` | Fog Bank | Pad | Sound | Pad | Keep. |
| `gantry` | Gantry | Piece | Piece | Pieces | Rebuild. 7 song-local composites dissolve: 4 become sounds, drums become Gantry Kit, mix becomes post FX, riser is D14. |
| `glacier` | Glacier | Pad | Sound | Pad | Keep. |
| `glass-coast` | Glass Coast | Groove | Loop | Loops | Rebuild. Sounds: Octave Bass, Saw Arp (new), Groove Saw. Kit: Groove Kit. Bus chorus stays. |
| `glass-elevator` | Glass Elevator | Keys | Sound | Keys | Keep. |
| `glass-needle` | Glass Needle | Lead | Sound | Lead | Keep. |
| `gossamer` | Gossamer | Pluck | Sound | Pluck | Keep. |
| `gumdrop` | Gumdrop | Pluck | Sound | Pluck | Keep. |
| `gutter` | Gutter | Bass | Sound | Bass | Keep. |
| `hand-bell` | Hand Bell | Keys | Sound | Keys | Keep. |
| `horn-section` | Horn Section | Lead | Sound | Lead | Keep. |
| `hot-wire` | Hot Wire | Lead | Sound | Lead | Keep. |
| `lamp-oil` | Lamp Oil | Groove | Loop | Loops | Rebuild. Sounds: Sine Sub, Dub Stab (new), Groove Saw. Kit: Groove Kit. The stab's own delay moves to a post FX send. |
| `lantern` | Lantern | Lead | Sound | Lead | Keep. |
| `laundromat` | Laundromat | Piece | Piece | Pieces | Rebuild. 6 bank composites become references. Identity piece: rebuild first. |
| `lichen` | Lichen | Piece | Piece | Pieces | Rebuild. 8 bank composites become references. Random melodies stay as sequencers driving two new sounds. |
| `linoleum` | Linoleum | Keys | Sound | Keys | Keep. |
| `loading-dock` | Loading Dock | Groove | Piece | Pieces | Rebuild as a Piece (it has 5 cues). Sounds: Dock Bass, Dock Stab (new), Groove Saw. Kit: Dock Kit. Riser: D14. |
| `loud-mouth` | Loud Mouth | Lead | Sound | Lead | Keep. Clock: synced LFO on the vowel, delay. Merge? With Vox Chop. |
| `low-tide` | Low Tide | Bass | Sound | Bass | Keep. |
| `matinee` | Matinee | Keys | Sound | Keys | Keep. |
| `maw` | Maw | Voice | Sound | Voice | Keep. |
| `neon-highway` | Neon Highway | Lead | Sound | Lead | Keep. |
| `oak-stave` | Oak Stave | Bass | Sound | Bass | Keep. Same oscillators as Oatmeal; the envelopes differ, so it is not a merge. |
| `oatmeal` | Oatmeal | Bass | Sound | Bass | Keep. |
| `oracle` | Oracle | Voice | Sound | Voice | Keep. |
| `ore-cart` | Ore Cart | Groove | Loop | Loops | Rebuild. Sounds: Octave Bass, Square Stab, Groove Saw. Kit: Groove Kit. Bus ladder stays. |
| `parquet-loop` | Parquet Loop | Keys | Sound | Keys | Keep. Clock: synced LFO on the cutoff, delay. |
| `pawn-shop` | Pawn Shop | Piece | Piece | Pieces | Rebuild. Sounds: 3 new. Kit: Drum Kit. Vinyl noise: D14. |
| `picture-window` | Picture Window | Pad | Sound | Pad | Keep. |
| `pig-iron` | Pig Iron | Lead | Sound | Lead | Keep. |
| `pulpit` | Pulpit | Keys | Sound | Keys | Keep. |
| `pump-house` | Pump House | Pad | Sound | Pad | Keep. Clock: clock.div gates a gain envelope (pump), delay. |
| `rail-yard` | Rail Yard | Bass | Sound | Bass | Keep. Clock: as Pump House. Merge? With Steel Toe. |
| `rain-gutter` | Rain Gutter | Pluck | Sound | Pluck | Keep. |
| `rivet-gun` | Rivet Gun | Pluck | Sound | Pluck | Keep. |
| `roller-rink` | Roller Rink | Piece | Piece | Pieces | Rebuild. Sounds: 4 new. Kit: Drum Kit. |
| `rooftop` | Rooftop | Pad | Sound | Pad | Keep. |
| `rope-walk` | Rope Walk | Groove | Loop | Loops | Rebuild. Sounds: Octave Bass, Saw Stab, Groove Saw. Kit: Groove Kit. Bus phaser stays. |
| `rosewood` | Rosewood | Pluck | Sound | Pluck | Keep. |
| `rubber-band` | Rubber Band | Bass | Sound | Bass | Keep. |
| `salt-flat` | Salt Flat | Pad | Sound | Pad | Keep. |
| `scaffold` | Scaffold | Keys | Sound | Keys | Keep. |
| `scrap-metal` | Scrap Metal | Groove | Loop | Loops | Rebuild. Sounds: Octave Bass, Talk Stab (new), Groove Saw. Kit: Groove Kit. Bus bitcrusher stays. |
| `short-circuit` | Short Circuit | Lead | Sound | Lead | Keep. |
| `slab-city` | Slab City | Groove | Loop | Loops | Rebuild. Sounds: 808 Glide (new), Soft Saw Pad (new). Kit: Groove Kit. |
| `slate-roof` | Slate Roof | Bass | Sound | Bass | Keep. |
| `snowmelt` | Snowmelt | Keys | Sound | Keys | Keep. |
| `sock-puppet` | Sock Puppet | Voice | Sound | Voice | Keep. Clock: synced LFO on the vowel. |
| `soft-sine` | Soft Sine | Lead | Sound | Lead | Keep. |
| `spark-plug` | Spark Plug | Pluck | Sound | Pluck | Keep. |
| `spillway` | Spillway | Piece | Piece | Pieces | Rebuild. Sounds: 4 new. Kit: Drum Kit. |
| `spinet` | Spinet | Keys | Sound | Keys | Keep. |
| `spun-sugar` | Spun Sugar | Lead | Sound | Lead | Keep. |
| `static-garden` | Static Garden | Pad | Sound | Pad | Keep. |
| `steel-toe` | Steel Toe | Bass | Sound | Bass | Keep. Clock: as Pump House. Merge? With Rail Yard. |
| `still-water` | Still Water | Groove | Loop | Loops | Rebuild. Sounds: Sine Sub, Tri Bell (new), Groove Tri (new). Kit: Still Kit (new). |
| `stoop-sale` | Stoop Sale | Groove | Loop | Loops | Rebuild. Sounds: Sine Sub, Seventh Chord (new), Groove Tri. Kit: Groove Kit. Vinyl noise: D14. |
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
today. Each loses its `clock` (and `clock.div`) module and gets
`sequence = false`. D1 asks what replaces the tempo-locked movement.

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
that the part does not have. So every part below maps to a **new** sound
preset. Where an existing preset comes close, it is named as a
merge candidate (3.4) and is not used silently. The pieces sound good, and a
substitution that changes them is a taste call for Kosta, not a mapping
decision.

Grooves and pieces are treated differently:

- **Grooves (becoming Loops):** parts that share a graph are merged into one
  new sound. Their small envelope differences become macro positions, such
  as a Decay macro, stored on the reference. The grooves are rebuilt anyway,
  and one shared Octave Bass is the point of a library.
- **Pieces:** each part is extracted as it is into its own new sound. The
  pieces are the identity sounds (Laundromat, Balcony), so nothing in them
  changes as a side effect of the migration. Similar piece parts are listed as
  merge candidates, for a later decision made by ear (D7).

The working names below are descriptive. Final names follow D11.

### 3.2 Grooves

Every Groove except Loading Dock has the same played voice on `midi.in`: one
`osc.va` into a ladder filter at 3500 Hz, amp envelope 2/300/0.6/90 and filter
envelope 2/200/0.3/100. The oscillator differs:

- saw at C4 with unison 2 in most;
- saw at C3 in Brick Dust, Fault Line and Glass Coast;
- square at C3 in Corner Store;
- triangle at C4 in Lamp Oil, Still Water and Stoop Sale.

This becomes **Groove Saw** (Keys), with an Octave macro and a Wave macro that
covers the square. The triangle versions become **Groove Tri** (Keys). Every
Groove also has a master bus (drive, ladder, compressor keyed from the kick,
delay and reverb). That bus is the Loop's post FX and stays in the Loop.

Envelopes are written as attack / decay / sustain / release, in ms except
sustain.

| Groove | Part (graph from the file) | Maps to |
|---|---|---|
| acid-line | 303 bass: seq12 notes, slide from seq13 through slew and crossfade, saw C2 into ladder 180 Hz res 0.25, accent envelope on cutoff, amp 1/160/0.8/30 | Acid Line Bass (new, Bass). The slide sequencer stays in the Loop and drives the sound's Glide macro. |
| acid-line | Played voice | Groove Saw (new, Keys) |
| brick-dust | Bass: saw C2 unison 2 + square C1, 1/160/0.8/40 | Octave Bass (new, Bass) |
| brick-dust | Played voice (saw C3) | Groove Saw |
| copper-mile | Bass: saw C2 + square C1, 2/180/0.7/40 | Octave Bass |
| copper-mile | Stab: saw C4 unison 3 + square C3, 1/140/0/50 | Saw Stab (new, Pluck) |
| copper-mile | Played voice | Groove Saw |
| corner-store | Bass (`kabl.sequenced-part-sub`): saw C2 + square C1, 1/140/0.4/40 | Octave Bass |
| corner-store | Stab: square C3 + square C2, SVF 1900 Hz, 1/110/0/40 | Square Stab (new, Pluck) |
| corner-store | Played voice (square C3) | Groove Saw (Wave macro on square) |
| dune-buggy | Sub: sine C2 + square C1, 2/300/0.7/60 | Sine Sub (new, Bass) |
| dune-buggy | Chord stab: saw C3 unison 2 + square C2, SVF 2000 Hz, 1/130/0.4/30 | Chord Stab (new, Keys) |
| dune-buggy | Played voice | Groove Saw |
| fault-line | Reese: saw C2 unison 2 detune 6 + square C1, 3/400/0.9/60 | Reese Bass (new, Bass) |
| fault-line | Played voice (saw C3) | Groove Saw |
| glass-coast | Octave bass: saw C2 unison 2 detune 12 + square C1, 1/150/0.6/40 | Octave Bass (Detune macro up) |
| glass-coast | Arp: saw C3 unison 4 + square C2, SVF 2400 Hz, 3/260/0.35/240 | Saw Arp (new, Pluck) |
| glass-coast | Played voice (saw C3) | Groove Saw |
| lamp-oil | Sub: sine C2 + square C1, 6/500/0.8/200 | Sine Sub |
| lamp-oil | Dub chord stab: saw C3 unison 3 + square G3, SVF 300 Hz, own delay, 3/220/0/110 | Dub Stab (new, Keys). The delay moves to the Loop's post FX as a send. |
| lamp-oil | Played voice (triangle) | Groove Tri (new, Keys) |
| ore-cart | Rumble bass: saw C2 + square C1, 1/120/0.6/30 | Octave Bass |
| ore-cart | Stab: square C4 unison 2 + square C3, 1/100/0/40 | Square Stab |
| ore-cart | Played voice | Groove Saw |
| rope-walk | Bass: saw C2 + square C1, 2/170/0.7/40 | Octave Bass |
| rope-walk | Stab: saw C3 unison 3 + square C2, SVF 2000 Hz, 1/160/0/60 | Saw Stab |
| rope-walk | Played voice | Groove Saw |
| scrap-metal | Bass: saw C2 unison 2 + square C1, 1/150/0.7/40 | Octave Bass |
| scrap-metal | Talking stab: saw C3 unison 2 + square C2 through formant and SVF 2400 Hz, 1/130/0.4/40 | Talk Stab (new, Voice) |
| scrap-metal | Played voice | Groove Saw |
| slab-city | 808: sine C2 + square C1, 2/700/0.35/140, slew glide | 808 Glide (new, Bass) |
| slab-city | Played voice: saw unison 2 detune 14, slow amp 80/900/0.55/800 | Soft Saw Pad (new, Pad) |
| still-water | Slow bass: sine C2 + square C1, 200/800/0.7/1500 | Sine Sub (Attack macro up) |
| still-water | Bell: triangle C5 + square C4, 20/1200/0/1500 | Tri Bell (new, Keys) |
| still-water | Played voice (triangle) | Groove Tri |
| stoop-sale | Sub: sine C2 + square C1, 3/300/0.6/80 | Sine Sub |
| stoop-sale | Seventh chord: triangle C4 + square C3, 3/400/0.5/200 | Seventh Chord (new, Keys) |
| stoop-sale | Vinyl noise | Inline or Vinyl Crackle (new, FX), per D14 |
| stoop-sale | Played voice (triangle) | Groove Tri |
| loading-dock | Bass: saw unison 2 detune 12, 1/200/0.35/60 | Dock Bass (new, Bass). It has no square sub, so it is not Octave Bass. |
| loading-dock | Stab: square pulse width 35 unison 2, 1/20/0/60, through drive | Dock Stab (new, Pluck) |
| loading-dock | Played voice | Groove Saw |
| loading-dock | Noise riser | Inline or Noise Riser (new, FX), per D14 |

### 3.3 Pieces

In every piece, the played part (on `midi.in`) is a saw at C4 with unison 2
or 3 (Lichen: triangle at C4 with unison 2). Each piece keeps its own, since
pieces are extracted as they are, and all of them are merge candidates
against Groove Saw.

| Piece | Part (graph from the file) | Maps to |
|---|---|---|
| balcony | Bass (Sequenced Part + Sub): saw C2 + sine C1, SVF 600 Hz, 2/200/0.6/80 | Balcony Bass (new, Bass) |
| balcony | Three chord voices (Sequenced Part ×3): saw C4 unison 3, SVF 2500 Hz, 20/400/0.6/300 | Balcony Chord (new, Keys). One poly reference played by three sequencer lanes, or three references to it. |
| balcony | Arp: triangle C5, SVF 6000 Hz, 1/300/0/100 | Balcony Arp (new, Pluck) |
| balcony | Played: saw C4 unison 2 | Balcony Keys (new, Keys) |
| balcony | Drum Kit composite, kick tune 55 Hz decay 280 | Drum Kit (new kit), Tune macro |
| dead-calm | Drone: saw C2 unison 6 detune 22, SVF 900 Hz | Dead Calm Drone (new, Pad) |
| dead-calm | Pad voices: saw C3 unison 4, detune 16 and 14, SVF 1800 and 2200 Hz, 1800/800/0.9/3000 | Dead Calm Pad (new, Pad). Two references with different Cutoff macro values. |
| dead-calm | Cluster: triangle C3 unison 3 detune 45, SVF 300 Hz | Dead Calm Cluster (new, Pad) |
| dead-calm | Bell: sine C5, 2/1500/0/1800 | Sine Bell (new, Keys) |
| dead-calm | Played: saw C4 unison 3 | Dead Calm Keys (new, Keys) |
| dead-calm | Noise riser | D14 |
| dead-calm | Drums: kick tune 40 decay 1800 (impact), tom tune 90 decay 600 (heartbeat), plus snare (decay 200), clap and hat | Impact Kit (new kit) |
| estuary | Pads: 3× saw C3 unison 4, SVF 1400 Hz, 1500/800/0.9/2500 | Estuary Pad (new, Pad) |
| estuary | Bells: sine at C5, C5, C6 and C5, 2/1800/0/2000 | Sine Bell (shared with Dead Calm only if D7 merges them; otherwise Estuary Bell, new, Keys) |
| estuary | Drone: sine C1, 3000/800/0.9/3000 | Trivially simple: inline sine (D14) or Sine Drone (new, Pad) |
| estuary | Triangle C4 unison 3, SVF 5000 Hz, slow | Estuary Shimmer (new, Pad) |
| estuary | Saw C2 unison 2, SVF 500 Hz, slow | Estuary Low (new, Bass) |
| estuary | Played: saw C4 unison 3 | Estuary Keys (new, Keys) |
| estuary | Sea noise | D14 |
| gantry | Rumble (gantry-rumble): saw C2, SVF 160 Hz, 1/160/0.5/60 | Gantry Rumble (new, Bass) |
| gantry | Stab (gantry-stab): saw C3 + sine C2 + noise, SVF 4000 Hz, ladder 500 Hz res 0.25, three short envelopes, drive, compressor, limiter | Gantry Stab (new, Pluck). The compressor and limiter stay in the sound, since they shape the hit. |
| gantry | Pads (gantry-pads): 2× saw C3 unison 5 detune 18, 400/300/0.9/700, ladder 140 Hz | Gantry Pad (new, Pad) |
| gantry | Keys (gantry-keys, played): saw C4 unison 2 | Gantry Keys (new, Keys) |
| gantry | Riser (gantry-riser): noise into VCA | D14 |
| gantry | Drums (gantry-drums): kick tune 52 decay 300 drive 10 | Gantry Kit (new kit) |
| gantry | Mix (gantry-mix) | Becomes the piece's post FX, built from `kabl.glue-bus` and `kabl.space` |
| laundromat | Octave bass: saw C2 unison 2, SVF 800 Hz, 1/140/0.5/50 | Laundromat Bass (new, Bass) |
| laundromat | Two stab lines: square C3 unison 2 detune 14, SVF 3000 Hz, 1/200/0.7/40 | Laundromat Stab (new, Pluck). Two references. |
| laundromat | Played: saw C4 unison 2 | Laundromat Keys (new, Keys) |
| laundromat | Drum Kit composite, kick tune 55 Hz decay 250 drive 8 | Drum Kit, Tune, Decay and Drive macros |
| lichen | Bass: saw C2, SVF 600 Hz, 2/160/0.5/60 | Lichen Bass (new, Bass) |
| lichen | Stab: square C5 pulse width 30, 1/160/0.4/60 | Lichen Stab (new, Pluck) |
| lichen | Pad: saw C3 unison 4, 800/600/0.9/1500 | Lichen Pad (new, Pad) |
| lichen | Random melody A: `random` into quantizer (stays in the piece) into saw unison 2 with ladder and filter envelope, 2/320/0/380 | Lichen Pluck (new, Pluck) |
| lichen | Random melody B: `random` into quantizer (stays) into triangle, 2/700/0/760 | Lichen Tri (new, Pluck) |
| lichen | Played: triangle C4 unison 2 | Lichen Keys (new, Keys) |
| lichen | Drums: quieter (−16 to −22 dB), tom tune 180 decay 170 | Soft Kit (new kit) |
| pawn-shop | Sub: sine C2, 5/300/0.7/120 | Trivially simple: inline (D14) or Pawn Sub (new, Bass) |
| pawn-shop | Three chord voices: saw C4 unison 2, SVF 1100 Hz, 8/500/0.4/300 | Pawn Chord (new, Keys) |
| pawn-shop | Played: saw | Pawn Keys (new, Keys) |
| pawn-shop | Vinyl noise | D14 |
| pawn-shop | Drum Kit, kick tune 55 decay 350 | Drum Kit |
| roller-rink | Bass: saw C2 unison 2, SVF 900 Hz, 2/150/0.7/60 | Rink Bass (new, Bass) |
| roller-rink | Three chord voices: saw C4 unison 5 detune 18, SVF 3000 Hz, 80/400/0.8/500 | Rink Chord (new, Pad) |
| roller-rink | Arp: square C4, 1/160/0.3/60 | Rink Arp (new, Pluck) |
| roller-rink | Played: saw C4 unison 3 | Rink Keys (new, Keys) |
| roller-rink | Drum Kit, kick tune 52, snare decay 150 | Drum Kit |
| spillway | Sub: sine C2, 3/200/0.8/80 | Trivially simple: inline (D14) or Spillway Sub (new, Bass) |
| spillway | Reese: saw C3 unison 2 detune 2, SVF 500 Hz | Spillway Reese (new, Bass) |
| spillway | Pad: 2× saw C3 unison 4, SVF 1600 Hz, 400/300/0.9/700 | Spillway Pad (new, Pad) |
| spillway | Played: saw C4 unison 2 | Spillway Keys (new, Keys) |
| spillway | Drum Kit, kick tune 52 decay 200 | Drum Kit |

New presets this needs, before any D7 merge:

- **Groove sounds (16):** Acid Line Bass, Octave Bass, Sine Sub, 808 Glide,
  Reese Bass, Dock Bass, Saw Stab, Square Stab, Chord Stab, Dub Stab, Talk
  Stab, Saw Arp, Tri Bell, Seventh Chord, Soft Saw Pad and Dock Stab, plus
  Groove Saw and Groove Tri as the two played voices.
- **Piece sounds:** about 40, one per row above.
- **D14 sounds:** Noise Riser, Vinyl Crackle and Sea Noise, if D14 makes them
  presets.
- **Kits and hits:** as listed in [section 4.6](#46-kits-and-hits-to-build).

### 3.4 Merge candidates

Similarity is judged on the module graph only: the module kinds and wiring,
the oscillator waveforms and octave offsets, the filter type, and the envelope
class. It is not judged by ear. A candidate is merged only after a full-mix
A/B check (D7, D8).

| Candidates | What matches | What differs |
|---|---|---|
| Loud Mouth, Vox Chop | Saw C4 unison 2 or 3 + square, formant, clock-synced LFO on the vowel, tempo delay | Vox Chop adds a clock.div gain envelope (chop). |
| Rail Yard, Steel Toe | Saw C4 unison 2 + square C3, ladder, drive, compressor, clock.div gain envelope, tempo delay | Amp 2/190/0.8/50 against 6/180/0.8/45 (same class). Filter envelope not compared. |
| Octave Bass group: Acid Rain, Cinder Block, Rail Yard, Steel Toe, Gutter, Tail Light, and the new Octave Bass | Saw plus a square one octave down, short attack, sustain above 0 | Unison count, extra layers (Gutter: a second square; Tail Light: saw C3), bitcrusher on Cinder Block and Gutter. Octave Bass sits two octaves lower in the grooves, but a played note can shift that. |
| Sine Sub, Pawn Sub, Spillway Sub, Low Tide, Tar Pit | Sine-based sub | Sine Sub adds a square one octave down. Low Tide and Tar Pit add a triangle. |
| Groove Saw and every piece's Keys | Saw C4 unison 2 or 3, played on `midi.in` | Filter and envelope per piece. |
| Sine Bell, Estuary Bell, Glass Needle | Sine at C5 | Glass Needle adds a sine an octave up; the bells have long decay and no sustain. |
| Saw Stab, Chord Stab, Balcony Chord, Rink Chord, Pawn Chord | Saw stack through SVF | Unison, cutoff, and sustain (0 for stabs, above 0 for chords). |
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
| Hit | A reference to a Percussion hit preset (id, version, hash; see 5.1) | (empty) |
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

The recommended default is the General MIDI drum map. It is what every DAW
piano roll, drum pad and MIDI file already uses (D5).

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

| Hit (Percussion) | Built from | Used by |
|---|---|---|
| Groove Kick | `drum.kick`. Decay and Drive macros cover d160–330 ms and drive 3–8. | 13 grooves |
| Deep Kick | `drum.kick`, decay 500, drive 0 | still-water |
| Tuned Kick | `drum.kick` at the `kabl.drum-kit` defaults, Tune macro (52–55 Hz) | balcony, laundromat, lichen, pawn-shop, roller-rink, spillway |
| Gantry Kick | `drum.kick`, tune 52, decay 300, drive 10 | gantry, loading-dock |
| Impact Kick | `drum.kick`, tune 40, decay 1800 | dead-calm |
| Snare | `drum.snare`, Decay macro (70, 130, 150, 180, 200, 220 and 240 ms appear) | all kits but Dock |
| Clap | `drum.clap` | all kits |
| Hat | `drum.hat`, mod wheel closed/open (4.3) | all kits |
| Tom | `drum.tom`, Tune macro (untuned in grooves; 110, 120 and 180 Hz in pieces) | all kits but Impact and Dock |
| Heartbeat Tom | `drum.tom`, tune 90, decay 600 | dead-calm |
| Rim, Snap, Cymbal, Ride, Shaker, Cowbell | No `drum.*` module exists for these (D9) | none yet; they fill the note map |

| Kit | Slots | Replaces |
|---|---|---|
| Groove Kit | Groove Kick, Snare, Clap, Hat, Tom | the `drum.grid` voices of 13 grooves |
| Still Kit | Deep Kick, Snare, Clap, Hat (−2 dB), Tom | still-water |
| Soft Kit | Tuned Kick (tune 55, decay 260, −10 dB), Snare (decay 180, −20 dB), Clap (−16 dB), Hat (−22 dB), Tom (tune 180, decay 170, −20 dB) | lichen |
| Drum Kit | Tuned Kick, Snare, Clap, Hat, Tom, with a Bus Tone macro | `kabl.drum-kit` in balcony, laundromat, pawn-shop, roller-rink, spillway |
| Gantry Kit | Gantry Kick, Snare, Clap, Hat, Tom | gantry-drums |
| Impact Kit | Impact Kick, Snare (decay 200), Clap, Hat, Heartbeat Tom. All five are wired from the `drum.grid` in dead-calm. | dead-calm |
| Dock Kit | Gantry Kick, Clap, Hat. The loading-dock kick has the same decay 300 and drive 10; it leaves tune at the module default of 50 Hz (`crates/modules/src/builtins/drums.rs`), where Gantry sets 52 Hz. The slot's Tune covers the difference. | loading-dock |

## 5. References, loops, freezing and migration

### 5.1 How a Loop or Piece references a factory preset

A part in a Loop or Piece stores a reference, not a copy (mockup: [piece
parts](organisation/piece-parts.svg)). This is a new on-disk shape in
`checkpoint.json`, so its exact schema is a later slice reviewed on its own.
It holds:

| Field | Example | Why |
|---|---|---|
| Preset id | `factory:bass/octave-bass` or `user:<path>` | Which preset to load |
| Version | `1` | Which version (see 5.3 and D4) |
| Content hash | SHA-256 of the preset's `checkpoint.json` | Detects a changed preset |
| Name at save time | `Octave Bass` | Shown when the preset is missing |
| Macro values | `{m1: 0.4, m3: 0.7}` | The part's settings. Macros are the only knobs a reference exposes, so a part cannot drift from its sound in hidden ways. |
| Transpose, level, pan | `-24 st`, `-3 dB`, `0` | Placement in the mix |
| FX mode | `full` or `dry` (D2) | Whether the sound's own delay and reverb play inside the piece |

Ports: a referenced sound appears in the rack as one card with its macros, a
Notes/MIDI input and a stereo Out, so sequencers cable to it as they cable to
`midi.in` today.

**When the preset is missing** (deleted user preset, renamed id): the part
loads as a silent placeholder card that shows the stored name and a "missing
sound" badge. The patch still opens, sequences still run, and nothing else
changes. The user can pick a replacement, and the macro values are kept when
the macro names match. Whether to also embed a fallback copy is D3.

**When the preset changed** (the hash differs): before v1, the part loads the
new version and the rack shows a "changed since saved" mark until the patch is
saved again. After v1, a factory sound changes only through the re-check flow
in 5.3, whose PR updates the stored hash in every factory dependant, so at load
this only happens with user presets.

**Edit from inside a piece:** a referenced sound is read-only in the piece.
**Make local** copies it to a user preset and repoints the reference to that
copy. That keeps the rule "no copies inside a piece" and still lets a user
tweak.

### 5.2 Loops and Pieces

See [1.1](#11-how-a-loop-differs-from-a-piece). Both reference sounds and
kits the same way, and both may hold macros and post FX. Only cues and
sections separate them. Loops get the new category **Loops**, which replaces
Groove. `CATEGORIES` and `SHELVES` change in the same slice as the first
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

Whether a post-v1 change edits the file in place or adds a v2 file that the
same PR moves every dependant onto is D4. Both run this flow; neither lets a
dependant stay on an unchecked version.

### 5.4 Migration order and checks

Each step is its own slice. Steps 1–3 are code. The rest are preset work.

1. **Reference part and kit in code.** The reference card, the kit card,
   Make local, missing and changed marks, the Loops category and shelf, and
   the dependency and hash test (5.3).
2. **Hits and kits** (4.6), built from the current drum params.
3. **Identity pieces first: Laundromat, then Balcony.** Extract their sounds
   (3.3), rebuild each piece from references, and check it (below). These set
   the pattern for the rest.
4. **Gantry and Lichen.** They hold the song-local and bank composites that
   started this.
5. **The other pieces:** Dead Calm, Estuary, Pawn Shop, Roller Rink, Spillway,
   and Loading Dock (now a Piece).
6. **Grooves to Loops**, with the merged groove sounds (3.2).
7. **Merges** among existing Sounds (3.4), only after D7 and D8.
8. **Tags, descriptions and images pass** (section 6), then freeze for v1.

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
- **Structure check**, part of the test in 5.3: the rebuilt piece contains no
  song-local composite and no inline voice beyond D14's allowance.

## 6. Tags, descriptions and images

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

### 6.4 Images

- Every factory preset gets a small image: a 2-second offline render of a
  fixed note or pattern, drawn as a spectrogram.
- It is generated by a script at build time and never drawn by hand, so it
  always matches the sound.
- User presets get one generated when they are saved.
- Whether to ship images at all is D10.

### 6.5 What the browser shows

| Where | Shows |
|---|---|
| Shelves | Two groups. **Sounds**: Bass, Lead, Keys, Pad, Pluck, Strings, Wind, Voice, FX and Percussion. **Sequenced**: Loops and Pieces. Empty shelves are hidden. |
| List row | Play button, image thumbnail, name, kind badge (Hit, Kit, Loop, Piece; none for a plain Sound), macro names, up to 3 tags, star. |
| Detail view | Larger image, description, all tags, and fields such as tempo and cue count. A Sound shows **Used by**, listing the Loops and Pieces that reference it. A Loop or Piece shows **Uses**, listing its sounds and kit, each clickable. |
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

Proposed homes:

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

The full decision is D13.

## 8. Decisions for Kosta

Each decision gives the question, the options and their consequences, and a
recommendation. Nothing here is decided until Kosta answers.

**D1. How do the 10 clock Sounds lose their clock?** The rule holds: a Sound
has no sequencer, clock or cues. Ten Sounds use a clock today for a pump, a
synced LFO or a tempo delay (section 2). The question is what replaces that
movement.

- (a) Replace the `clock` with a read-only tempo input (the host or patch
  tempo as a number, with no gates). The LFO sync and the delay time read the
  tempo from it, and the pump envelope becomes a tempo-synced LFO shape. The
  sounds stay close to today's, but this needs a tempo-input module in code
  before these 10 can migrate.
- (b) Free-running: LFO rates in Hz and delay times in ms, set to the current
  tempo. No code is needed, but the movement drifts against the beat at any
  other tempo.
- (c) Remove the tempo-locked movement entirely. No code is needed, but the
  character of Pump House, Rail Yard, Steel Toe and Vox Chop is lost.
- *Recommendation:* (a).

**D2. A referenced Sound's own delay and reverb inside a piece.** Almost every
Sound has its own delay and reverb tail.

- (a) Keep the full sound. A piece then stacks its post FX on the sound's
  tails, which can wash out.
- (b) A per-reference **dry** mode bypasses the sound's post FX block, and the
  piece supplies the space. This needs the post FX to be marked in each
  sound.
- (c) A convention that each sound has a macro named Space. Today 48 of the
  100 presets name a macro Space, Room, Echo, Verb, Reverb, Delay or Wet, so
  this needs a pass over the rest.
- *Recommendation:* (b), with the FX block marked in each sound during the
  tag pass.

**D3. A missing reference.**

- (a) Silent placeholder with its name (5.1). Small files, but a user piece
  loses a part when a user sound is deleted.
- (b) For references to **user** presets only, also keep a fallback copy,
  used only when the user preset is missing. Factory references never carry a
  copy. A user's piece survives deleting a user sound, but it carries a copy
  that can drift from the user's library.
- *Recommendation:* (a). Add (b) later only if losing user parts turns out to
  matter in practice.

**D4. How a factory sound changes after v1.** The rule holds: any change to a
factory sound after v1 re-checks every Loop, Piece and Kit that uses it. The
question is only how the change is recorded. In both options the hash test
(5.3) fails until every dependant is updated and re-checked in the same PR.

- (a) Edit in place. The preset keeps one file. The PR updates the stored hash
  in every dependant. This is the simplest, and the file history (git) is the
  only record of the old sound.
- (b) Add a new version file (`v2` next to `v1`, as in the composite bank).
  The same PR moves every factory dependant to `v2` and removes `v1`, and
  the test fails while any factory reference still points to an old version.
  The version number shows in the browser, but there are more files and steps
  for the same re-check.
- *Recommendation:* (a).

**D5. Kit note map.**

- (a) General MIDI (36 kick, 38 snare, 42/46 hats, and so on). It matches DAWs
  and MIDI files.
- (b) Chromatic from C1 (36, 37, 38, ... in slot order). Simple, but it does
  not match anything outside kabl.
- *Recommendation:* (a).

**D6. The bank composites `kabl.drum-kit`, `kabl.sequenced-part` and
`kabl.sequenced-part-sub`.** These bundle sequencers or drum voices with whole
sounds.

- (a) Retire them from the bank's palette after migration. Existing user
  patches keep their embedded composite snapshots (item D09 of the
  ACCEPTANCE-V1 milestone, `docs/ACCEPTANCE-V1.md`), so nothing breaks.
- (b) Keep them as they are.
- *Recommendation:* (a). Kits replace `kabl.drum-kit`, and a `seq` plus a
  referenced sound replaces sequenced-part.

**D7. Merging parts.**

- (a) Merge groove parts into shared sounds (3.2) and extract piece parts as
  they are (3.3). Grooves may change slightly; pieces do not.
- (b) Extract everything as it is (about 80 new sounds, since each groove's
  parts would be separate, and many would be near-duplicates).
- (c) Merge everything by graph (fewest sounds, but the pieces may change).
- *Recommendation:* (a). Piece-part merges follow later by full-mix A/B.

**D8. Merging existing Sounds** (3.4): Vox Chop and Loud Mouth, Rail Yard
and Steel Toe.

- (a) Merge each pair into one preset with a macro for the difference.
- (b) Keep all.
- *Recommendation:* decide pair by pair on a full-mix A/B. Keep all if in
  doubt.

**D9. Hits with no drum module** (rim, snap, cymbal, ride, shaker, cowbell).

- (a) Build them as hit presets from generic modules (noise, osc, filter,
  envelope).
- (b) Add `drum.*` modules for them first, which is code work.
- (c) Leave them out of v1 and keep those notes empty.
- *Recommendation:* (a) for rim, snap and shaker; (c) for cymbal and ride
  until a module exists.

**D10. Images in the browser.**

- (a) Generated spectrogram thumbnails (6.4). They always match the sound and
  cost no hand work, but they need a render script and a thumbnail slot in
  the browser, and some sounds will look alike.
- (b) No images. Nothing to build or keep in sync, but the browser stays
  text only, and sounds are told apart only by name, tags and audition.
- (c) Hand-drawn art per preset. Most distinctive, but someone has to draw
  about 160 images (100 presets plus the new sounds), and the art does not
  follow a changed sound.
- *Recommendation:* (a).

**D11. Names for the about 57 new sounds** (18 groove sounds and 39 piece
parts).

- (a) House style (two-word place and object names, like Rail Yard).
- (b) Descriptive names (Octave Bass, Laundromat Stab).
- *Recommendation:* (a) for shared sounds, (b) for piece-specific parts so
  their origin stays obvious.

**D12. May a Loop hold more than one pattern** (A/B variations switched by a
macro)?

- (a) No: one pattern.
- (b) Yes, switched by a macro but not by a cue.
- *Recommendation:* (a). Variation by macro already works through sequencer
  params. Switching patterns makes a Piece.

**D13. Patches outside `patches/presets`** (section 7). There are 48 of them.
They show in the factory browser today, mixed in with the factory sounds.

- (a) Move the 47 demos to an **Examples** section of the browser (and
  `init-keyboard` to the New patch template), apart from the
  Sounds and Sequenced shelves. They stay one click away as feature demos,
  and the factory shelves hold only factory presets. This needs the browser
  to know the section.
- (b) Remove them from the factory browser. They stay on disk for tests and
  docs. The browser is cleanest, but users lose the demos.
- (c) Leave them as they are. No work, but the shelves keep demos and the
  6 patches in the unknown "Sequence" category.
- *Recommendation:* (a).

**D14. What may stay inline.** Kosta's line is "trivially simple, such as a
bare sine". The borderline cases are the noise risers (Dead Calm, Gantry,
Loading Dock), the vinyl and sea noise (Stoop Sale, Pawn Shop, Estuary), and
the sine subs (Pawn Shop, Spillway, Estuary drone).

- (a) Inline means one oscillator or noise source, one envelope and one VCA,
  with no filter. Then all of these stay inline.
- (b) Only a bare sine. Then the noises become FX sounds (Noise Riser, Vinyl
  Crackle, Sea Noise).
- *Recommendation:* (a).

## 9. Mockups

All three are **drawn (SVG), not captures**. They show layout and content,
not final styling.

- [browser-shelves.svg](organisation/browser-shelves.svg): the Sounds and
  Sequenced shelf groups, the Percussion shelf with Kits and Hits filters, and
  a detail view with "Used by".
- [kit-in-rack.svg](organisation/kit-in-rack.svg): the Groove Kit as one rack
  card with slots, note map, pan, choke and ports.
- [piece-parts.svg](organisation/piece-parts.svg): Laundromat rebuilt, with
  its parts as reference cards driven by sequencers, the kit, and post FX.
