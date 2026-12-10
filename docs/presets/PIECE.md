# Piece presets (9 self-playing pieces with cues)

Generator: `tools/examples/presets_piece.rs` (`write`, `clips`, `phrases`, `levels`, `library`). Patches:
`patches/presets/<slug>/`. Clips: `docs/presets/clips/piece/` (per piece `<slug>.mp3`, one run of the
cues as meant, and `<slug>-tour.mp3`, the four macros 20 s each; index in `tours.txt`).

Every piece: press Run, launch the cues with the pads or CC 40+. The first cue is the stored sound. Cue
morphs are in beats; the "bar" column is where the clip run launches each cue (a player launches them
whenever).

**Full pieces.** The pieces are becoming whole songs, Gantry first (the pilot); the others still have cues
that move the macros only while every sequencer keeps playing. The recipe for a full piece:

- **Bank switching per cue.** Every `seq` and the `drum.grid` hold four banks. Bank A is the piece's own
  phrase (its identity, and what loads); B to D are variations of it: a verse line, a break on other
  chords, a busier peak, a groove without the kick. A cue switches banks, and the switch lands on the next
  bar.
- **Part groups.** The parts a player wants to vary between sections go in part groups (at most four,
  each at most four cues, so every group cue has a pad in bank B): Gantry has Drums (the drum grid) and
  Stab (the acid line), one cue per bank. A group owns the targets its cues set; nothing else sets them.
- **Sections pick.** Sections (group 0, the bank A pads in order) set the sound macros, the part levels
  and the banks of the parts no group owns, and pick one cue in every part group. So a section launched
  in any order, or while another one is still morphing, lands on its whole sound, and a group cue
  launched on its own changes that one part until the next section brings it back; nothing can be left
  silent with no cue that brings it back. Each section with its picks fits one launch (16 sequencers, 16
  macro targets: `cues::pick_fits`).
- **Part levels.** A second macro module sets each part's level, from silent at 0 to its place in the mix at
  1 (stored). Sections move it with the four sound macros, so a section brings parts in and out. Put the
  kick on it only if the piece still passes the factory level test, which turns every macro down to
  0.15: a techno piece's loudness is mostly its kick. Gantry's Kick part passes it; otherwise the grid
  banks take the kick out. A piece has at most these two macro
  modules: the sound macros (pinned, CC 20 and up) and the part levels (unpinned, no CC); a sound preset
  has exactly one (`every_preset_keeps_to_the_brief` in `crates/ui/tests/presets.rs`).
- **Song arc.** Sections in song order (the first `cues` module is what the pads play; pad bank A
  reaches the first eight, CC 40 and up all of them): an intro that is the stored sound, sections that
  build, drop, break and peak, an outro, and an ending that fades on its phrase. A launch morphs over at
  most 16 beats, so a longer fade is several sections, each taking the next step. No cue stops the
  transport: the player stops the clock after the ending.
- **Clip.** The cue run (`clips`) is the whole song, its cues on musical bars, group cues on their own
  where the song wants them (Gantry: 112 bars, 3 min 24 s, and a 2.5 s tail after the clock stops).

All pieces have **4 macros** (the norm; Lichen has a fifth, Focus, on CC 24), no limiter (gain staging
only), no hiss by default (texture is on a macro), peaks <= -1 dBFS at every macro position and in the
all-at-1 check. No piece is in `LOUD_EXCEPTIONS`.

| Piece | Genre | BPM | Cues (bar, morph beats) | Drums | Signature |
|---|---|---|---|---|---|
| Gantry | techno, a whole club track | 132 | Intro 0, Pads 8 (16), Verse 16 (8), Build 24 (4), Rise 32 (16), Drop 40 (0), Break 56 (16), Rise 72, Peak 80 (0), Outro 96 (16), End 104 (16), Fade 2 108 (16); group cues Full 4, Busy 48, Drive 88 | yes | no |
| Dead Calm | cinematic swell | 66 | Hush 0, Swell 4 (16), Impact 8 (0), Aftermath 12 (16) | toms, impact | no |
| Pawn Shop | boom bap | 88 | Verse 0, Hook 6 (4), Bridge 12 (4), Outro 18 (8) | yes | no |
| Laundromat | filtered disco | 122 | Loop 0, Cut-up 4 (0), Break 12 (4), Full 16 (8) | yes | **yes** (dry: no echo, no room) |
| Spillway | drum and bass | 174 | Intro 0, Build 4 (16), Drop 8 (0), Rolldown 12 (8) | yes | no |
| Balcony | pop loop with sections | 104 | Verse 0, Pre 4 (8), Chorus 8 (0), Bridge 12 (4), Last Chorus 16 (0) | yes | no |
| Estuary | ambient, polymeter and probability | 60 | Low Tide 0, Rising 4 (16), High Tide 10 (16), Ebb 16 (16) | none | no |
| Lichen | experimental, random loops in polymeter | 112 | Spore 0, Colony 4 (16), Bloom 12 (8), Die-back 20 (16) | yes | no |
| Roller Rink | synthwave | 100 | Intro 0, Verse 4 (0), Chorus 8 (0), Break 14 (4) | yes | no |

Genre spread follows the BRIEF table (techno, cinematic, hip-hop, disco, drum and bass, pop, ambient,
experimental, synthwave); two signature pieces at most (Laundromat; Gantry is dry as well but is not tagged).
Names are distinct from every other preset in the bank.

## What kabl shows off

Gantry: ducking compressor driven by the kick, riser and filter on one macro. Dead Calm: probability
steps (the bell plays half its notes), a slow 8-step drone against a heartbeat of toms. Pawn Shop: swing
as a macro, a worn-tape pitch wobble whose depth is a macro. Laundromat: bitcrush and drive on the bus,
stabs from ticks to chords by gate length. Spillway: beating reese against a sub, ghost snares. Balcony:
chord progression, hidden arpeggio, chorus. Estuary: three bells with cycles of 5, 7 and 11 against a
4-beat bar, chance on single steps. Lichen: random loops of 7 and 5 values held to D dorian through cables
with their own step patterns, drums looping in 5, 7 and 9 against 16 (polymeter). Roller Rink: running
eighths, gated snare, arpeggio, chorus.

## Per piece

Macro tables: "stored" is the value in the first cue. What you hear is from the descriptions in the
patches and the tours.

### 1. Gantry (132 BPM, techno)

Idea: a four-on-the-floor techno track with the music ducking to the kick, built as a whole club track
with a DJ-friendly arc: drums and bass to mix in, the pad and then the stab coming in, a build and a
rise that take the kick out, a drop on the downbeat, a break that breathes, a peak above the drop, an
outro that keeps the stab and the pad over drums and bass, and an 8-bar ending that fades the whole mix
down on its phrase. Every change is on a 4-, 8- or 16-bar phrase, and no part plays unchanged for more
than 16 bars. Bank A of every part is what loads; the stab's bank A is the original one-bar phrase with
an answer bar that climbs to the high E. The other banks vary the same motif in A minor: stab B sparse E
and G (on every break chord), C eighths of A pushing to sixteenths (the build), D the original filled in
with its answer an octave up (the peak); rumble B follows A A F G, C one note a bar on the break's roots,
D octave pops on the peak's roots; the pads move from A A F G to F G Am Em in the break, F G with a line
that climbs A B C D in the rise, and Am C G F in the drop and the peak. Grid B is kick and hats (intro,
ending), C has no kick and a tom roll that thickens to the bar line (rise, break), D the peak groove.

Generator switch: `GANTRY_VARIANT=b presets_piece write|clips ...` builds a second, deeper and
rolling arrangement (136 bars, 4 min 8 s: a 24-bar break on C G Am F with a melody in the stab, the
rise after the break); the factory patch is the default, `a`, described here (112 bars, 3 min 24 s).

Two part groups, one cue per bank (A to D): **Drums** owns the drum grid (Full, Groove, Lift, Rolling;
bank B pads 1-4, top row, CC 51-54) and **Stab** owns the acid line, seq 11 (Main, Sparse, Drive, Busy;
bank B pads 5-8, bottom row, CC 55-58). Eleven sections, CC 40-50 in order; pad bank A plays the
first eight (Intro to Peak), the cues panel all of them:

| Section | Bar (morph) | Banks rumble, pad low, pad high | Drums, Stab | Climb, Rumble, Acid, Pump | Top, Toms, Stab, Pad, Vary, Kick, Fade |
|---|---|---|---|---|---|---|
| Intro | 0 (0) | A A A | Groove, Main | 0.5 0.35 0.15 0.55 (stored) | 1 0 0 0 0 1 0 |
| Pads | 8 (16) | A A A | Full, Sparse | 0.45 0.8 0.1 0.8 | 1 0.3 0 0.45 0 1 0 |
| Verse | 16 (8) | A A A | Full, Sparse | 0.55 0.8 0.1 0.8 | 1 0.3 1 0.35 0 1 0 |
| Build | 24 (4) | A C C | Full, Drive | 0.3 0.6 0.4 0.6 | 0.8 0.5 0.7 0.7 0 1 0 |
| Rise | 32 (16) | A C C | Lift, Drive | 1 0.4 0.7 0 | 1 1 0.6 0.9 0 1 0 |
| Drop | 40 (0) | D D D | Full, Main | 0.9 1 0.9 1 | 0.9 0 1 0.9 0 1 0 |
| Break | 56 (16) | C B B | Lift, Sparse | 0.45 0.95 0.3 0.25 | 0.35 0 0.7 0.7 1 1 0 |
| Peak | 80 (0) | D D D | Rolling, Busy | 1 1 1 1 | 1 1 1 0.9 1 1 0 |
| Outro | 96 (16) | A A A | Full, Sparse | 0.35 0.6 0.2 0.7 | 1 0.3 1 0.6 1 1 0 |
| End | 104 (16) | A A A | Groove, Sparse | 0.25 0.5 0.1 0.5 | 0.3 0 0.6 0.8 1 0 0.2 |
| Fade 2 | 108 (16) | A A A | Groove, Sparse | 0.25 0.5 0.1 0.5 | 0.3 0 0.6 0.8 1 0 0.4 |

Morph is in beats and a launch morphs over at most 16 beats (4 bars, `MAX_MORPH_BEATS` in
`crates/ui/src/cues.rs`), so no section stores more. The ending is two sections, End and Fade 2,
each moving Fade by 0.2 over its 4 bars: one 8-bar fade of 20.8 dB, 2.6 dB a bar, that is
smooth because the second step starts where the first one stopped, and stops where the last bar is
still heard (14.5 LU under the Outro); the player then stops the clock and the song ends on its
releases and echo. Launched live, any of them takes the
mix down from where it is to its own level over 4 bars; any other section brings it back up.

The clip's run: Intro at bar 0 (kick and hats), Drums Full at 4, Pads 8, Verse 16 (the stab), Build 24,
Rise 32, Drop 40, Stab Busy at 48, Break 56, Rise again at 72, Peak 80, Stab Drive at 88, Outro 96, End
104, Fade 2 108, to the end at 112, where the clip stops the clock; the keys play the A minor chord on the Drop
and the Peak. Every section sets its three banks and all eleven macros and picks a cue in both groups.
Parts (the second macro module) scale each part's level from 0 to its stored mix level: Top the hats
and clap, Toms the toms, Stab the acid line after its filter, Pad both pads before the bus drive, Kick
the kick in the kit (the duck still hears it, so the music keeps pumping as the kick goes), and Fade
the output level (0 to -52 dB). Vary is the stab's variation, made with modules and cables: an LFO
square on 8 beats into a VCA into the stab sequencer's `direction`, so the line runs forwards for four
bars and backwards for the next four, and a random value per bar into a second VCA into the stab
filter's cutoff, so each bar of the line is a little brighter or darker; Vary is both VCAs' level. Both
follow the transport, so a section launched live with Vary up turns the line on the same 4-bar grid
as the clip. The rumble stays off the parts module (see the recipe).

Stab states, by bar (A, from the drums-, bass- and pad-muted render, notes in semitones over C, one
token per 16th): bars 40-41 (Drop, Vary 0) play the plain line, `- - - 9 - 12 - - 9 - 16 - 12 - 7 -` then `9 - - 9 - 12 - - 9 - 16 - 19 - 16 -`; bars 80-83 (Peak, Vary 1) the forward state, `- - 9 - - 12 - 9 - - 16 - 19 - 12 -`, its 16 and 19 swapping every other bar; bars 84-87 the reversed state, `- - 16 - 19 - 21 - - 12 - 9 - - 9 -`. B at its Peak (bars 96-99 and 100-103) turns the same way: `- - 12 - 16 - 12 - - 9 - - 19 - 16 -`, then `- - 19 - 21 - - 9 - - 16 - 12 - 9 -`.

| Macro | Stored | 0 to 1 | Moves |
|---|---|---|---|
| Climb | 0.50 | muffled and dark, to open with a rising noise riser | master ladder cutoff 140 Hz to 7 kHz and its resonance, riser gain, hat/clap filter 6 to 18 kHz; level-compensated by 8 dB |
| Rumble | 0.35 | the off-beat bass from out to full, and its notes lengthen | bass gain, gate length, its filter |
| Acid | 0.15 | a short, clean pluck to a driven punch over a sub, brighter and squealing | stab filter-envelope decay 60 to 140 ms and resonance 0.25 to 0.55; sub and tick levels, the crossfade from the dry voice to the driven, compressed one (see Stab voice) |
| Pump | 0.55 | music barely ducks to the kick hard pumping, and the riser goes back down | ducker threshold and makeup, riser gain (down) |

Flags: Pump and Rumble are level-type (pump, bass in).

#### Mix and transitions

The recipe the other pieces follow when they become whole songs. Gantry's numbers are from the
offline 48 kHz renders of both variants, bar by bar (round 2, December 2026; "before" is round 1).

- **Master bus.** The master only catches peaks (BRIEF.md, "Master chain"): `Spec::master` brings
  every part into the final mix 4.6 dB down (the levels of the two final mixers) and puts a limiter
  after it with no push and a -1.6 dBFS ceiling, as a safety catch. No glue compressor and no drive
  on the whole mix: until December 2026 a glue compressor (-14 dB, 2:1), a soft drive (12 dB in) and
  a limiter pushed 3 dB stood here, and they rode the stab down by up to 3.5 dB on every bass note,
  made sum and difference tones at 260-350 Hz between stab and bass, and took the crest from 18.2 to
  9.9 dB. Now the mix reaches the limiter at -3.3 dBFS at most and `master_audit` measures 0.0 dB of
  gain reduction, no crest change and no intermodulation (below -120 dB). The song is quieter for it:
  integrated -19.8 LUFS, LRA 6.8 LU, sample peak -4.2 dBFS (A; before -10.2 LUFS, LRA 5.4 LU). The
  glue's and drive's ids stay unused, so every later module keeps its id and its random stream.
- **No clicks.** The detector (`clicks` below) finds 0 clicks in the drums-muted renders of both variants, and in the full mix 5 (A) and 10 (B) off-grid events, every one a drum onset (before: 146 (A) and 191 (B) in the drums-muted renders; 53 and 74 off-grid events in the full mix, 6 and 19 of them outside drum onsets).
- **One voice per stab note.** A detuned unison on a free-running oscillator starts each note at a
  random phase between its two voices, so some notes lose their fundamental: with unison 2 the
  fundamental's share of a stab note ranged -22.2 to -0.9 dB (mean -4.2, sd 5.2), heard as a glitchy,
  dissonant undertone. With one voice it is -2.2 to -1.9 dB (sd 0.1). The filter does not ring out of
  key: the strongest 1.5-6 kHz peak of each note sits on the note's harmonic series (mean distance
  0.02 harmonics, 0.25 would be random).
- **Every part legible.** In each section the stab, the bass, the hats and the clap sit within 12 dB
  of the mix as section means (K-weighted energy over all the section's bars, the mix against the mix
  minus the part), unless the section takes the part out on purpose (Intro: no stab, no pad; End and
  the Fades: no clap) or ducks it on purpose (the duck pulls the music under every kick; that counts,
  since it is what the part sounds like in the mix). The rule is on section means: a single bar may dip
  further, for a fill or a tom roll. Hats and clap are quieter by nature (short, bright, little
  K-weighted energy), so their floor is 32 dB for the hats and 23 dB for the clap, as section means, outside the breaks (Top at 0.25-0.35 on purpose) and the ending. Round 2 (A, B): stab -1.5 to -12.2 dB wherever it plays (the -12.2 is A's Verse, which morphs it in over its first 2 bars, and the ending, which thins it), bass -3.1 to -12.5, pad -0.3 to -10.4; hats -22.4 to -31.4 and clap -15.0 to -22.3 outside the breaks and the ending (before: hats -34.2 to -65.3, clap -19.5 to -39.5).
- **No jumps.** Short-term loudness (3 s) changes at most 4 LU from one bar to the next, except a
  hit listed by bar. Round 2: at most 3.8 LU (A, bar 120, in the fade) and 3.6 LU (B, bar 128), so no hit to list. The cause of the old spikes was the duck: a kick-less section at Pump 0
  released a 45 dB duck at once. The duck goes at most 22 dB deep and the comp's makeup at most 5 dB,
  and the sections morph their part levels over the cue's morph.
- **Intros lead in, outros keep the music, endings fade on the phrase.** An intro is drums and bass;
  the pad comes in 8 bars in and the stab 8 bars later (B 16 bars in, with nothing else at bar 0). The
  outro keeps the stab and the pad over drums and bass. A's last 8 bars fade the mix
  20.8 dB, the kick going first, and it ends on bar 112 (3:24.1) on a short tail once the clock stops: Outro -19.7, End -24.7, Fade 2 -34.2 LUFS, the tail -45.4 LUFS and under -60 dBFS 2.5 s after the stop (before: a 16-bar fade of 52 dB to bar 128, 3:53.2, whose last 4 bars at -63 LUFS could not be heard). B's last 16 bars fade the mix 52 dB and it ends on bar 136 (4:07.8).
- **No shrill pad.** Outside the risers the mix's 2.5-6 kHz band stays at least 18 dB under the
  whole mix; the Climb ladder tops out at 7 kHz rather than 12 kHz.

How to measure. `GANTRY_MUTE=stab|bass|pad|hat|clap|drums|riser|keys` (comma-separated for
several) builds the clips without those parts, so the mix minus that render is the part as it
sounds in the mix. Only `clips` reads it: `write` refuses to run with it set, so it can never reach the patches.

Diagnostic clips. `GANTRY_CLIP=ref|human|vary` builds the clips with one change against the
song as written (`ref`, the default), for judging by ear which one moves it the right way. Like the
mute, only `clips` reads it and `write` refuses to run with it set. The ids of every module stay as
written, so the noise and chance streams match `ref`.

- `human`: the clock swings 20 %, the hats play a velocity per step position (beats and the
  off-beat open hat loud, ghosts between) and the stab's sequencer velocities play through a VCA
  in front of the stab voice's output gain (by step position, accents at 100 %, 3 dB make-up), where before every stab step had one level.
- `vary`: Groove and Sparse hold variants of Rolling and Busy, launched at bar 84, and Full at bar 88
  under the Drive stab, so from the Peak at bar 80 (2:26) the stab and the hats change every four bars. The
  intro and verse that play those banks change with them.

Stab voice. The stored stab is `blend`: the `pluck` below, with `punch`'s extra layers (a sine sub
an octave under the line, a band-passed noise tick on each note's start, a soft drive of 6 dB and
the compressor) fading in on Acid, so Acid 0 is the pluck and Acid 1 the punch on the pluck's
filter (owner, December 2026: "something in between ... the 'punch level' being tied to some
macro"). Acid moves the sub and tick levels in the mixer before the ladder from 0 to 0.5 and 0.4,
and crossfades after the amplitude VCA from the dry voice (level 1 to 0) to the same signal
through the drive and the compressor, 1.6 dB up (0 to 1: `punch`'s trim over `pluck`'s). It still
lengthens the filter envelope (60 to 140 ms) and raises the resonance (0.25 to 0.55), as for the
pluck. The sections set Acid near the pluck where the song is quiet and near the punch at the
drop: Pads and Verse 0.1, Build 0.4, Rise 0.7, Drop 0.9, Break 0.3, Peak 1, Outro 0.2, End and
Fade 2 0.1 (the Intro keeps the stored 0.15; the stab is silent there). Before, they were 0.3,
0.3, 0.55, 0.85, 0.6, 0.45, 0.9, 0.3, 0.2 and 0.2; the stab is the only part Acid moves, so the
filter envelope and the resonance moved with the layers: shorter and cleaner in the Verse, Break
and Outro, longer and more resonant in the Drop and the Peak.

Measured on the stab alone in the Peak window (bars 80 to 96.5, 154 notes) with Acid held by
`GANTRY_ACID`:

| Acid | Solo | -20 dB median / max | Attack median / max | Against `pluck` at that Acid |
|---|---|---|---|---|
| 0 | -22.8 LUFS | 74 / 84 ms | 2.0 / 3.5 ms | identical (difference exactly 0) |
| 0.5 | -23.2 LUFS | 76 / 88 ms | 1.5 / 4.0 ms | |
| 1 | -23.3 LUFS | 73 / 93 ms | 1.5 / 5.0 ms | layers and crossfade 4.6 dB under the pluck; `punch` at Acid 1: -23.2 LUFS |

No note is still within 20 dB of its peak when the next one starts, at any Acid. The full mix of
the window measures -17.8 LUFS at all three.

Mod wheel. CC 1 drives Acid: the played voice's keyboard (`midi.in`) sends its `wheel` output
(CC 1, 0..1) on a modulation route of amount 1 onto the macro's `m3`, as the factory presets'
wheel routes do. The route adds to the value the sections set and the sum stops at 1, so the wheel
pushes the stab from the section's Acid toward the full punch (all the way at full wheel, whatever
the section), and at rest it adds nothing: the song plays as its cues set it. Acid's own CC stays
22 (`cc.m3`), as `every_preset_keeps_to_the_brief` (`crates/ui/tests/presets.rs`) asks.

`GANTRY_ACID=<0..1>` (`clips` only, `write` refuses it) holds Acid there in every section and the
stored sound, for hearing the stab from pluck to punch on one passage. `GANTRY_WHEEL=<0..127>`
(`clips` only) holds the mod wheel there for the whole render, for measuring it.

The stab has a limiter of its own. Without it the stab breaks the master rule:
`master_audit -- gantry` measures a pre-master peak of +1.2 dBFS (`FAIL: peak, crest`). The
short voices hold `ref`'s loudness with notes a quarter as long, so their peaks stand 4 to 8 dB
higher. With the pluck alone, the peak is about -1.5 dBFS, so the layers are not the cause.

Two fixes were compared by ear, and the limiter won. Each was the least that passes the
audit (-3.2 dBFS, ok):

- A trim: the whole stab down 6 dB (5.5 measures -2.9).
- A limiter on the stab's own channel, ceiling -3.5 dB and release 50 ms (-3 measures -3.0 and
  fails), with the stab's level otherwise unchanged.

On the stab alone over the song, the limiter's gain reduction is 9.4 dB at most and 2.6 dB on
average (master_audit's measure: 50 ms frames against the stab without it). The stab alone in
the Peak window falls from -23.3 to -26.0 LUFS. The full mix's Peak window measures -18.3 LUFS
with the limiter, against -17.8 LUFS without. `GANTRY_STABFIX=none` (`clips` only, `write`
refuses it) leaves the limiter out, for hearing and measuring the stab without it. `ref` never
has one.

Other stab voices. The old stab (a 30 % pulse through a resonant filter, gated hard, no space of
its own) reads as arcadey. `GANTRY_STAB=blend|ref|house|dub|brass|big|pluck|chord|punch` swaps
the voice (`ref` is the pulse) and keeps everything else: the same sequencer, notes, rhythm,
accents, Acid and Vary moves. Like the clips above, only `clips` reads it and `write` refuses to
run with it set. With any voice but `ref`, the pulse's sound modules are removed; removing a module
leaves every other module's id as written. Every variant is saws through
a ladder with its own envelope (opened further on accents, its decay and resonance on Acid), shaped
attack and release, and each oscillator drifting slowly by about 9 cents at its own rate. The first
four also send into a space of their own that joins the final mix after the duck; the send follows
the Stab part level.

- `house`: root, fifth and octave, five detuned saws each, a fast filter snap, a small room.
- `dub`: root, fourth and fifth, dark and softly attacked, into a dotted-eighth ping-pong echo and
  a long, dark room.
- `brass`: one note on five detuned saws over a sine sub, a filter that swells in over 12 ms,
  gentle drive and a little room.
- `big`: a wide seven-voice stack and its octave, a sub, a band-passed noise tick on each note,
  compressed, then a chorus and a short room.

Those four smear (owner, December 2026: "all smeared and barely legible"). Measured in the Peak,
bars 80 to 96.5, on the stab alone with and without its send: their space is 1.2 (brass) to 8.4 dB
(dub) louder than the dry voice, where `ref` has none, and their amplitude envelopes hold a sustain
of 0.3 to 0.45 through the gate, so 139 to 154 of the 156 notes are still within 20 dB of their
peak when the next note starts, and with the space the level falls only 3.5 to 5.8 dB between
notes (`ref`: 83 held, 18 dB). Dub and brass also attack slowly (median 6.5 and 5.5 ms, up to 21.5
and 10 ms). The three voices below are built against that: one saw a note (no unison), no space at
all, a 0.5 ms attack and a decay to sustain 0, so a note is gone before the next 16th whatever the
gate does. Acid still opens their filter longer and raises its resonance, but no longer lengthens
the note as it does `ref`'s. Each is trimmed to `ref`'s loudness alone (-23.0 LUFS in that window,
within 0.2 LU), so the full mix measures the same -17.8 LUFS with any of them. The numbers below
are at the Peak's Acid of 0.9 then.

- `pluck`: one saw through a ladder snapped open over four octaves and shut again in 60 ms. A note
  falls 20 dB in 76 ms (median; at most 85 ms), attack 2.0 ms (at most 4.0).
- `chord`: root, fourth and octave, one saw each: a stack of three notes, not a unison of one (no
  fifth, which put a major seventh over the rumble), a little brighter and longer: 85 ms (at most
  99), attack 2.5 ms (at most 4.5).
- `punch`: one saw over a sine sub, a band-passed noise tick on the start, driven and compressed so
  every note lands the same: 70 ms (at most 88), attack 1.5 ms (at most 5.0).

Attack is from 30 dB under a note's peak to 3 dB under it, on a 5 ms RMS envelope (0.5 ms hop); the
-20 dB time is from that start, searched up to the next note.

`GANTRY_MUTE` also takes `riser` and `keys`; `GANTRY_MUTE=bass,pad,drums,riser,keys` leaves the
stab alone (the kick still drives the duck).

Undertone suspects. `GANTRY_FIX=master|clash|beat` (comma-separated, `clips` only, `write`
refuses it) removes one suspect for the stab's undertones at a time: `master` sends the joined
L/R straight out past the master (then the glue, drive and limiter; now the safety limiter); `clash` silences the chord's fifth; `beat`
takes the drift off and narrows the unison to three voices at 8 cents. Measured from bar 88 with
`dub`: without the master, stab and rumble add exactly (their residual is -149 dB); with the old
master (glue, drive and pushed limiter) they interacted at -13 dB, mostly the master riding the stab down by up to about 3.5 dB on each rumble
note, plus sum and difference tones (264, 307, 348 Hz) about 24 dB down. That master took the
mix's crest factor from 14.5 to 8.2 dB with 2 to 3 dB of gain reduction. In house and dub, 11 of
65 stab notes put the fifth a major seventh over the rumble (E or A over C or F). Drift adds
about 1 dB of slow wobble in dub.

```
GANTRY_VARIANT=b presets_piece write <dir> gantry
GANTRY_VARIANT=b GANTRY_MUTE=stab presets_piece clips <dir> <wav dir> gantry
GANTRY_CLIP=human presets_piece clips <dir> <wav dir> gantry
GANTRY_STAB=dub GANTRY_MUTE=bass,pad,drums,riser,keys presets_piece clips <dir> <wav dir> gantry
ffmpeg -v verbose -nostats -i gantry.wav -af ebur128=framelog=verbose:peak=true -f null -
```

The ffmpeg log gives momentary (M) and short-term (S) loudness every 100 ms and, in its summary,
the integrated loudness and the true peak; read S on each bar's last sample. For part levels,
K-weight the mix and the difference, and compare their energy per section.

Clicks: high-pass the render at 10 kHz (4th-order Butterworth) and take the energy of each 1 ms frame
per channel. A frame is a click when it is at least 10 dB over the 90th percentile of the frames 3 to
20 ms either side of it and above -70 dBFS; flagged frames within 30 ms are one event. The 90th
percentile keeps a note's own edges, which recur every cycle, out of the count. Run it on the
drums-muted render (`GANTRY_MUTE=drums`, which keeps the kick on the duck so the music moves as in the
mix), where every event is a click, and on the full mix keeping only events more than 4 ms off the 16th
grid; an off-grid event in the full mix whose drum stem (the mix minus the drums-muted render) rises
20 dB or more within 6 ms of it is a drum onset (a roll or ratchet), not a click.

### 2. Dead Calm (66 BPM, cinematic)

Idea: a minor drone and pad on slow steps (one step per bar), a dissonant cluster, a sparse bell that plays
half its notes by chance and a low impact with a heartbeat of toms. Sections: Hush, Swell (16-beat morph
into the build), Impact (no morph), Aftermath (16-beat morph back and a long room).

| Macro | Stored | 0 to 1 | Moves |
|---|---|---|---|
| Swell | 0.15 | brightness: closed and quiet to open with a riser fading in | master ladder 180 Hz to 9 kHz, riser, drone gain; level-type |
| Dread | 0.10 | harmony: nothing to a dark, beating tritone and semitone cluster | cluster gain -40 to -2 dB and its filter 300 Hz to 1.2 kHz (a triangle cluster an octave down, after the master filter so Swell does not hide it) |
| Pulse | 0.20 | rhythm: still to a heartbeat; toms and the impact come in and the stage throbs once a beat | tom (90 Hz, -10 dB) and impact mixer levels, depth of a beat-locked falling saw on the compressor makeup (0 to about 2 dB), makeup -1.1 dB over the travel |
| Hall | 0.60 | space: dry and narrow to a long echo and a wide 9 s room | echo and room mix, room width 0 to 100 %, **level-compensated by 6 dB** over its travel |

Distinctness (owner: "the macros seem similar"). Measured on the macro-alone renders at 0 and 1 (`macro_audit`
steps): change vectors over level, centroid, band balance, onsets, beat-rate level swing, stereo width,
flatness and pitch-class content. Before: Dread and Pulse barely moved the sound at the stored Swell (the
cluster sat under the closed master filter, the toms under the drone; change 3.5 and 3.0 against Swell's
14.7) and Swell and Dread pointed the same way (cosine 0.74). Now every macro moves 7.8 to 15 and the
largest cosine between two macros is 0.27 (mean 0.15): Swell brightness, Dread pitch content, Pulse a
beat-rate level swing, Hall stereo width. The cue run keeps its stored values; per cue the
loudness moves 0.1 to 0.9 dB (Impact the most, with its throb) and the stereo width a little.

Pulse toned down after owner feedback ("too much"): the whole-mix throb was 8.5 dB of beat-rate swing at 1; it is
now about 3 dB (depth -0.25 to -0.09, makeup compensation 3 to 1.1 dB) and the toms are 3 dB lower (-7 to -10
dB; the stored sound is 0.1 to 0.4 dB different from the redesign, the toms being a little quieter at 0.2).
Distinctness re-measured on the macro-alone renders (loudness, four bands with bands within 40 dB of the floor
ignored, width, onsets, beat-rate swing; the redesign's exact method is not in the repo): Pulse against any
other macro, largest cosine 0.08 (the band-only vectors of `macro_audit.py` put Pulse and Dread at 0.81
because both lift the near-silent upper bands, a floor artifact); the largest of all pairs is Dread against
Hall at 0.43, from the width term, both unchanged.

Flags: Swell and Pulse are level-type (they add parts). The piece's own first bar is nearly silent (every
line steps once per bar), so the tours were rendered after a 2-bar pre-roll (see Tools).

### 3. Pawn Shop (88 BPM, boom bap)

Idea: dusty boom bap with swing. Sections: Verse (muffled loop), Hook (opens up), Bridge (muffled and dusty),
Outro (swing dragging).

| Macro | Stored | 0 to 1 | Moves |
|---|---|---|---|
| Swing | 0.50 | straight to pushed-late off-beats | clock swing 20 to 80 |
| Dust | 0.00 | clean to vinyl hiss plus a worn-tape pitch wobble | hiss gain, LFO depth on the chord pitch |
| Tape | 0.85 | muffled and saturated to clean and open | master and hat filters, drive and trim |
| Room | 0.25 | dry to slapback echo and a small room | echo and room mix |

### 4. Laundromat (122 BPM, filtered disco; signature, dry: no echo, no room)

Idea: an octave bass and two off-beat stab lines with swing, ducking to the kick. Sections: Loop, Cut-up
(filter and crush up, stabs short), Break (dark, held chords), Full (everything open).

| Macro | Stored | 0 to 1 | Moves |
|---|---|---|---|
| Sweep | 0.45 | DJ filter closed to open, resonant when closed | master ladder 200 Hz to 14 kHz, resonance, hat/clap filter; level-compensated by 6 dB |
| Crunch | 0.20 | clean to bitcrushed and driven | bitcrusher mix, drive, trim |
| Stutter | 0.50 | clipped ticks to held chords | stab gate length 6 to 95 % |
| Pump | 0.60 | gentle to hard kick ducking | ducker threshold, makeup; level-type |

### 5. Spillway (174 BPM, drum and bass)

Idea: two-step kick and snare, a sine sub and a beating reese in F minor over a pad bed. Sections: Intro,
Build, Drop (sub and reese in), Rolldown (ghost snares, busy hats).

| Macro | Stored | 0 to 1 | Moves |
|---|---|---|---|
| Weight | 0.30 | no sub to a deep floor-shaking sub; level-type | sub gain -36 to -4 dB |
| Reese | 0.30 | slow, subtle beating to a moderate one | reese detune 2 to 18 cents (beat on the F2 fundamental 0.10 Hz at 0, 0.34 Hz stored, 0.91 Hz at 1; the first take was 4 to 40 cents, 0.20, 0.75, 2.0 Hz; the top was 14 cents, 0.71 Hz, before the owner asked for a little more at 1), its filter 500 Hz to 1.8 kHz, bus drive 4 to 14 dB with trim -3 to -8 dB |
| Break | 0.15 | plain two-step to ghost snares and busy hats | the ghost-snare and hat mixer levels (top kit mixer) |
| Haze | 0.50 | dry to echo and room | echo and room mix |

### 6. Balcony (104 BPM, pop with sections)

Idea: a four-chord progression in C with a round bass, kick and snare, an arpeggio under the chords and a
chorus. Sections: Verse, Pre (8-beat morph), Chorus, Bridge, Last Chorus.

| Macro | Stored | 0 to 1 | Moves |
|---|---|---|---|
| Lift | 0.40 | dark and narrow to open chords widened by a chorus | master ladder 600 Hz to 14 kHz, hat/clap filter, chorus mix 0 to 55 %; level-compensated by 5 dB |
| Sparkle | 0.15 | no arpeggio to a bright triangle arpeggio | arpeggio gain -40 to -8 dB |
| Bounce | 0.30 | steady chords to hard ducking to the kick; level-type | ducker threshold 0 to -30 dB, makeup |
| Room | 0.30 | dry to echo and a small room | echo and room mix |

### 7. Estuary (60 BPM, ambient, no drums)

Idea: slow pads, three bells cycling in 5, 7 and 11 steps with some steps by chance, a sine drone and a sea
of noise. Sections: Low Tide, Rising, High Tide (both 16-beat morphs), Ebb. High Tide is the climax by size,
not level: a crest that only opens when Tide and a second macro are both high (Tide x (m - c) / (1 - c),
c = 0.4 for Glitter, 0.2 for Depth) brings in a triangle shimmer two octaves over the pads on the added
ninths (Dm9, Bbadd9, Cadd9, Gadd9), a fourth bell cycling in 13 sixteenths, the pad roots an octave down, a
slow chorus (0.15 Hz, to 70 %), and a wider (60 to 100 %), longer (12 to 18 s), brighter (damp 3 to 6 kHz)
room at 20 points less mix; the master filter's output comes down to 0.25 of its level at the top. At the
stored sound, Low Tide and Ebb the crest is closed (Glitter under 0.4), so those cues are as before.

| Macro | Stored | 0 to 1 | Moves |
|---|---|---|---|
| Tide | 0.20 | dark pads to open pads with the sea rising | master ladder 300 Hz to 8 kHz, riser, level-compensated by 4 dB; opens the crest |
| Glitter | 0.30 | bells out to bells up, ringing longer | bell gains -40 to -10 dB, gate length 15 to 70 %; past 0.4 with Tide: shimmer, fourth bell, chorus, wider and longer room, crest level compensation |
| Depth | 0.25 | nothing to a drone from far below | drone gain -40 to -4 dB; past 0.2 with Tide: the low pad |
| Wash | 0.60 | dry to long echo and 12 s room | echo and room mix, **level-compensated by 2.5 dB** |

Flags: the output trim is +2 dB. At +4 the cue run peaked at -0.9 dBFS; at 0 the factory level test (`factory_levels_hold_the_target`) read -24.6 dBFS, below its -19 +- 5.5 window. The whole run is louder than the first cue (-14.3 LUFS over the run, -20.4 dB at the stored sound) because High Tide opens everything: say so in the description.

High Tide, bigger (owner: "not louder, just bigger"), measured on the cue run's steady High Tide (54.5-62.5 s), before and after the crest: integrated loudness -13.5 to -14.4 LUFS, peak -3.0 to -4.5 dBFS; L/R correlation 0.59 to 0.39, side/mid -5.8 to -3.6 dB; 95 % energy edge 1172 to 1758 Hz, spectral spread 1.45 to 1.58 octaves (log-frequency standard deviation); onsets 1.25 to 1.62 per second (400 Hz-8 kHz bands rising 10 dB). Low Tide and Ebb are unchanged (within 0.1 dB, correlation 0.63 and 0.56); Rising gets a little of the crest (-13.7 LUFS, correlation 0.53 to 0.49).

### 8. Lichen (112 BPM, experimental)

Idea: two random melodies quantized to D dorian, looping in 7 and 5 values, each through a cable with its
own step pattern, over a bass in 7, a stab in 5 and hats, open hats and toms in 5, 7 and 9 against 16.
Sections: Spore (loops repeat), Colony (they mutate), Bloom (full), Die-back (the melodies sink into echo).

Each line has its own register and timbre, so the polymeter can be followed: bass a low saw (D1 to D2,
low-pass 600 Hz), pad a dark bed under it (low-pass 700 Hz, -18 dB), the 7-loop a saw from C4 (ladder
1.5 kHz plus its envelope), the stab a bright pulse an octave higher (D5 to A5, low-pass 2.8 kHz), the
5-loop a triangle bell two octaves above the 7-loop; toms at 180 Hz above the bass, hats 7 dB up. The
master filter sits at 8 kHz (it was 3 kHz and took the stab's and the 5-loop's top off). The bus is
mono up to the room, so the separation is by register, timbre and filter band, not by panning.
Measured on solo and muted renders of the cue run (band-weighted SNR of each voice against the rest of
the mix, in the frames where it plays; worst cue, before -> after): 5-loop -7.5 -> +3.1 dB, 7-loop -4.5
-> -0.2 dB, toms -4.3 -> +1.6 dB, stab +3.3 -> +3.1 dB, bass +4.7 -> +7.4 dB. The hats are 11 dB louder
in the mix (-37 -> -26 dB) but share their band with the now open top (closed +2.4 -> 0.0 dB, open +1.6
-> +0.6 dB); the pad is a bed (-3.9 -> -7.0 dB).

Die-back: the two melodies go through a keys stage of their own (level, dotted-eighth echo with 55 %
feedback and a 1.8 kHz tone, 4.5 s room damped at 2 kHz). A route from Echo whose depth is Echo minus
Mutate moves it by Echo x (Echo - Mutate) of its travel: none at Bloom, 16 % at Spore, 3 % at Colony, all
of it at Die-back (Echo 0.8, Mutate 0). There the keys drop 9 dB, their filters fall to a sixth (7-loop
1.5 kHz to 250 Hz, 5-loop 7 kHz to 1.2 kHz) and their echo and room mixes rise to 64 % and 60 % (on top
of the shared 32 % echo and room); the dry keys are about 19 dB down. Before, Die-back only moved the
shared echo and room from 14 % to 32 % and the keys kept their level and tone (their share of the mix
-10.6 dB at Die-back, as at Spore). Now the 7-loop's share is -10.8 dB at Spore and -17.7 dB at Die-back,
the 5-loop's -14.4 and -21.7 dB, most of it echo.

Focus (owner: "the intro was good before, the peak is better now; only some stuff legible at the intro,
outro and break, everything at the peak"). A fifth macro, Focus (CC 24, pinned after Echo), sets how many
voices stand in front. The other four each have a job the cues need, and none of them reads as "clarity",
so Focus is its own knob rather than folded into one (the macro module has eight slots; the factory
level and peak tests move m1 to m4 and leave it at its stored value). At 0 the master filter is at
2.5 kHz (the old 3 kHz darkness), the stab is 11 dB down and filtered to 1.2 kHz, the 5-loop 20 dB down,
the toms 10, the snare 14.5 and the hats 16 dB down, and the pad is 2.5 dB down but brighter (1 kHz), a
blurred bed; the bass, the kick and the 7-loop stay in front. At 1 it is the separated mix above, with
the hats 3 dB and the snare 4.5 dB higher than before so they read at Bloom. Cues: Spore 0.1 (stored),
Colony 0.35, Bloom 1, Die-back 0 (on top of Echo's sink of the keys).

Legible voices per cue (each voice solo against the mix with it muted, band-weighted SNR in 1/3-octave
bands, median over the frames it plays, on the cue run with the played chords left in the rest; voices:
bass, stab, pad, 7-loop, 5-loop, kick, snare, hats, toms; legible above 0 dB). Before (cba55ac9): Spore
7, Colony 6, Bloom 6, Die-back 6. Now: Spore 3 (bass +9.2, 7-loop +5.8, kick +5.1; stab -1.0, the rest
-6 to -11), Colony 4 (bass, stab +2.4, 7-loop, kick; 5-loop -2.0), Bloom 8 (all but the pad, -4.1, a bed
as before; snare +1.4, hats +0.6), Die-back 2 (bass +9.1, kick +4.4; pad -1.9, the keys -2.8 and -14.6).

| Macro | Stored | 0 to 1 | Moves |
|---|---|---|---|
| Mutate | 0.05 | the random loops repeat exactly to changing as they come round | both random modules' change 0 to 70 % (and holds back Echo's sink of the keys) |
| Reach | 0.30 | a third to two octaves of range | both random modules' range 4 to 30 semitones |
| Gate | 0.40 | ticks to held notes on bass and stab | gate length 12 to 95 % |
| Echo | 0.35 | dry to echo and room; high with Mutate low, the melodies sink into their own echo and room | echo and room mix; keys level, filters, echo and room by Echo x (Echo - Mutate) |
| Focus | 0.10 | bass, kick and 7-loop in front, the rest dark and back, to every voice in its own band | master ladder 2.5 to 8 kHz; stab -24 to -13 dB and 1.2 to 2.8 kHz; 5-loop -28 to -8 dB; hats -22 to -6, snare -20 to -5.5, toms -20 to -10 dB; pad -20.5 to -18 dB and 1 kHz to 700 Hz |

### 9. Roller Rink (100 BPM, synthwave)

Idea: a running eighth-note bass, lush saw chords through a chorus, a pulse arpeggio, a kick and a big gated
snare in A minor. Sections: Intro, Verse, Chorus (all open), Break (filter closes, space up). Roller Rink's
first cue (Intro) is the stored sound.

| Macro | Stored | 0 to 1 | Moves |
|---|---|---|---|
| Glow | 0.20 | dark to open, a deep chorus spreading the chords | master ladder 400 Hz to 12 kHz, hat filter, chorus mix 0 to 60 %; level-compensated by 5 dB |
| Arp | 0.20 | arpeggio out to up, longer notes | arpeggio gain -40 to -6 dB, gate length 15 to 95 % |
| Gated | 0.20 | tight to a louder snare with a long gated tail | snare drive 0 to 18 dB, decay 150 to 900 ms |
| Space | 0.45 | dry to echo and room | echo and room mix |

## Checks

Loudness and peak per piece (`presets_piece levels`; peak dBFS / loudness dB, at the stored values
("normal"), every macro at 1 ("all"), and each macro alone at 1). Peaks are <= -1 dBFS everywhere.

| Piece | normal | all at 1 | m1 | m2 | m3 | m4 |
|---|---|---|---|---|---|---|
| Gantry | -1.6 / -13.9 | -1.6 / -11.8 | -1.6 / -15.4 | -1.6 / -11.5 | -1.6 / -14.5 | -1.6 / -11.3 |
| Dead Calm | -8.3 / -19.4 | -2.9 / -17.2 | -9.4 / -20.1 | -6.6 / -18.1 | -4.5 / -19.7 | -2.4 / -15.4 |
| Pawn Shop | -1.8 / -18.8 | -1.8 / -19.1 | -1.8 / -18.7 | -1.8 / -18.6 | -1.8 / -19.1 | -1.8 / -19.3 |
| Laundromat | -3.0 / -17.4 | -6.8 / -18.7 | -3.8 / -18.4 | -3.5 / -17.0 | -3.2 / -17.2 | -6.8 / -19.1 |
| Spillway | -4.4 / -20.6 | -1.9 / -17.8 | -4.3 / -19.5 | -4.9 / -19.4 | -4.1 / -20.3 | -3.9 / -20.4 |
| Balcony | -3.2 / -18.2 | -4.1 / -19.2 | -4.1 / -19.4 | -3.1 / -18.0 | -3.6 / -18.1 | -3.6 / -18.2 |
| Estuary | -7.6 / -20.4 | -2.1 / -16.5 | -8.0 / -21.7 | -4.3 / -19.1 | -7.6 / -18.9 | -4.2 / -18.1 |
| Lichen | -3.8 / -20.9 | -3.9 / -20.3 | -3.8 / -20.7 | -4.3 / -20.9 | -4.0 / -20.0 | -5.3 / -21.5 |
| Roller Rink | -4.5 / -18.5 | -2.1 / -18.1 | -4.2 / -19.8 | -4.3 / -18.0 | -4.5 / -18.4 | -3.9 / -18.5 |

Combination: all macros at 1 stays within about 2.5 dB of the stored loudness for every piece but Estuary
(Dead Calm +1.8, where the swell and the impact are meant to build; Spillway +2.7, the sub and the reese at
full); Estuary is +3.9, the crest fully open with the room at full (its High Tide cue is -0.9 dB under the
old one); no combination clips. The factory level test (`factory_levels_hold_the_target`) passes.

Clips (checked on the mp3s): cue runs 62-92 s at -14.1 to -17.2 LUFS, peaks -2.0 to -3.9 dBFS; tours 84 s
(four 20 s clips and 1 s gaps) at -14.9 to -17.8 LUFS; no silence over 1.4 s (n=-45 dB) anywhere; tour hold
levels (6 s at macro 0 against 6 s at macro 1) are within 3 dB for every macro of every piece except the
level-type ones (Dead Calm Swell about -3 dB).

Lichen with Focus: the table's m1 to m4 leave Focus at its stored 0.1, which is why the row is 1 to 2 dB
quieter than before (still in the level window). Focus at 1 (others swept as in the test): -2.0 / -20.1;
all five at 1: -1.9 / -19.6. The `macro_audit` renders (every macro at 8 steps, every pair at 1, all at 0
and 1, the tour sweeps; 63 renders) peak at -2.1 dBFS at worst (Reach with Focus). Cue run 63.5 s at
-18.0 LUFS (was -17.2: Spore and Die-back are sparser now), peak -2.5 dBFS; tour 105 s (five clips) at
-18.8 LUFS, peak -2.8 dBFS; tour holds Mutate +0.7, Reach +0.4, Gate +2.1, Echo -0.9, Focus +1.4 dB; no
silence over 1.4 s.

Level compensation of the two space macros that added level: Dead Calm Hall (6 dB) and Estuary Wash
(2.5 dB). Measured on the tour windows (6 s at 0, 6 s at 1): Hall +0.1 dB, Wash +1.6 dB; on steady renders
Hall -1.5 dB, and Wash +2.3 dB before its compensation. Dead Calm after its macro redesign: cue run -15.3
LUFS, peak -2.1 dBFS; tour -15.4 LUFS, peak -1.3 dBFS (Hall at 1, the widest room); tour holds Swell -2.2,
Dread +0.3, Hall +0.1 dB (Pulse -2.1 before the toning down, not re-measured).

## Tools

`MACRO_TOUR_PREROLL_BARS=<n>` (new, default 0) in `tools/examples/macro_audit.rs` tour mode renders `n`
bars first and drops them, so a piece with a slow intro (Dead Calm steps once per bar) is heard in its steady
state. The seven new tours use 2 bars.
