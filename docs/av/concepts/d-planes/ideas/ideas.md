# Ideas: what could stand in both planes

**Everything here is a proposal. None of these modules exists.** Costs and delays are estimates from `../../../PILLARS.md` or marked as mine. Techniques are credited from memory.

| Sheet | Shows |
|---|---|
| `I1-first-four.png` | Plate, Wildfire, Canyon, Path, each with both sides open |
| `I2-more.png` | Throat, Swarm, Lattice, Tape |
| `I3-instruments.png` | Three small instruments on two planes |

**The test I used.** Two modules and a wire can pass a number. A pillar earns its place only when *where* something is, or *what shape* it has, decides both what you hear and what you see. If a macro on two modules would do the same, it is out.

**"In time"** means the state lives with the sound and is exact to about a millisecond. A *level* from the picture plane reaches it 5-18 ms late, *pixels* 20-60 ms late. "Lives: sound" below means exactly this, so only exceptions are spelled out.

## Fourteen pillars
Ports are written `in → out`.

### 1. Plate: a metal plate you hit
- **State:** how strongly each of about 40 tones of one plate is ringing. **Hear:** bell, gong, glass, wood; or your own sound ringing through it. **See:** the lines where the plate stands still, as sand shows them (Chladni figures).
- **Sound:** Pitch, Strike, Sound → Out. **Picture:** Strike at X Y, Hand X Y, Hand → Picture, Height (bends other images). **Lives:** sound. The picture draws the slow ringing strengths, not the vibration, which would flicker.
- **More than a mapping:** the place you hit decides which tones ring, and a resting hand mutes the tones that move under it. Both follow from the figure. A spectrum display knows no places.
- **Dull if:** it only does bells. It needs bowing or sound fed through it to hold a pad. 40 ringing tones per voice is my number and unmeasured.

### 2. Wildfire: rhythm that spreads
- **State:** a 48 x 27 grid of cells that burn, rest, or are ready to burn (an excitable medium, Greenberg and Hastings). One move per clock step. **Hear:** a hit each time the front reaches one of three ears you placed. **See:** fronts and spirals of fire.
- **Sound:** Clock, Light → Ear 1, Ear 2, Ear 3. **Picture:** Ground (an image: dark burns fast, bright recovers slowly, white is a wall), Light at X Y → Picture, Heat. **Lives:** sound. Ground is made of pixels, but it is only read at the next step, so on a 1/16 at 124 BPM (121 ms) you would rarely notice the delay.
- **More than a mapping:** distance *is* delay. Drag an ear away and its hit comes later. A front that curls keeps going round, so it is a loop you can see.
- **Dull if:** nothing breaks the lap, or it goes out. In my small simulations one touch burned out after about two bars; a second and third touch close behind on uneven ground often made it curl and stay, but not always. Three ears on even ground all repeated every 12 steps, only shifted. An ear on slower ground answered every second lap, which is where it became a rhythm. `Keep` must be able to hold a good lap.

### 3. Canyon: an echo you can watch travel
- **State:** the last 4 s of sound, four walls, a mouth and an ear. **Hear:** echoes whose times are the distances. **See:** every sound leave as a ring, bounce, and pass the ear at the moment you hear it.
- **Sound:** In, Size → Out, Echo. **Picture:** Mouth X Y, Ear X Y, Walls → Picture. **Lives:** sound: 25 echoes from mirror images of the mouth (image-source method, Allen and Berkley).
- **More than a mapping:** `PILLARS.md` rightly says a delay line and an image buffer cannot be one state. Here there is no image buffer: the picture *is* the delay line, laid out in space. And as an echo is already stored before it sounds, the picture can draw it early and hit it exactly. Only the first ring is late.
- **Dull if:** the sound is dense; rings then turn to fog. It wants single hits. Raw distances also ignore the tempo, so `Snap` moves walls to beat lengths.

### 4. Path: a drawing that is a melody
- **State:** one drawn line of up to 128 points and a dot that runs along it in tempo. **Hear:** a note at every note line it crosses. Steep is a run, flat is a rest. **See:** the line, lit where the dot has been. Xenakis's UPIC is the ancestor of drawing sound.
- **Sound:** Clock, Reset → Pitch, Hit, Height. **Picture:** Bend, Bend at, Width → Picture, Dot X, Dot Y. **Lives:** sound.
- **More than a mapping:** rhythm and melody both come from one stroke, and you cannot change one without the other. The audience sees the next notes coming.
- **Dull if:** every line sounds like a scale going up and down, because a line crosses neighbours in order. It needs few, well-chosen note lines. This is the first thing to try on paper with the owner.

### 5. Throat: a tube you squeeze
- **State:** how wide a tube is at 32 places (Kelly-Lochbaum tube). **Hear:** whatever goes in comes out as a vowel, growl or whistle. **See:** the outline of a body that breathes.
- **Sound:** In, Pinch, Pinch at → Out. **Picture:** Pinch, Pinch at, Hue → Picture, Mouth. **Lives:** sound.
- **More than a mapping:** one pinch moves all resonances at once, in a way no single knob on Formant does. The outline is the filter. **Dull if:** the picture stays a vase. It needs the Warp node to become a creature.

### 6. Swarm: a voice per bird
- **State:** where 64 birds are (Reynolds flocking). Height is pitch, left to right is stereo. **Hear:** a cloud of sines that lands on your chord and scatters again. **See:** the flock finding its perches.
- **Sound:** Chord, Grip → Out, Order. **Picture:** Wind, Wind at, Fear → Picture, Centre X Y. **Lives:** sound, at the size limit of about 64 bodies.
- **More than a mapping:** each bird is one voice, so a stray is heard as a stray. **Dull if:** it only ever makes the big landing glide. `Chord` also needs all held notes at once, which a module does not get today: it would see their average.

### 7. Lattice: harmony as a place
- **State:** where a triangle sits on a net of notes (Euler's Tonnetz), and how pure the tuning is. **Hear:** three notes; one slide changes one note. **See:** the way the chord has come.
- **Sound:** Step, Root → Low, Middle, High. **Picture:** Pull X Y, Flip → Picture, Distance. **Lives:** sound; moves wait for the beat, so a late pull does no harm.
- **More than a mapping:** neighbours on the net are neighbours to the ear, so a picture that drifts gives harmony that drifts sensibly. **Dull if:** it looks like a textbook. The net must disappear in performance and leave only the trail.

### 8. Tape: one loop, two recordings
- **State:** one head and one order of eight pieces, over recorded sound and recorded frames. **Hear and see:** the same cut, repeat, reverse and overdub, together. With `Keep` below 1 it is the echo and the trail as one.
- **Sound:** In, Record, Jump → Out. **Picture:** Picture, Jump to → Picture, Head. **Lives:** both: the head with the sound, frames on the picture side, up to a frame late. 4 s at 640 x 360 and 30 frames per second is about 110 MB (calculated).
- **More than a mapping:** two loopers drift apart in edits; here there is one edit. It has two memories, so it is the least pure pillar of the eight and maybe the most used. **Dull if:** nothing worth recording goes in.

### 9. Fireflies: from rain to a groove
- **State:** 32 blinkers that pull each other into step (Kuramoto). **Hear:** scattered clicks that tighten into a pulse. **See:** random blinking that becomes one flash.
- **Sound:** Clock, Agree → Hit, Note. **Picture:** Wind, Agree → Picture, Order. **Lives:** sound. **More than a mapping:** neighbours agree first, so you see and hear small groups form. **Dull if:** fully agreed. It is one gesture, but a great one.

### 10. Web: strings between pins
- **State:** six pins and eight strings between them. **Hear:** plucks; length is pitch. **See:** the web, each string as wide as it rings.
- **Sound:** Pluck, Tighten → Out, Hit. **Picture:** Pull X Y, Pluck at → Picture, Tension. **Lives:** sound. **More than a mapping:** moving one pin retunes every string tied to it. **Dull if:** tuning by dragging is fiddly; needs snapping to a scale.

### 11. Coral: a waveform that grows
- **State:** two chemicals on a ring of 128 cells (reaction and diffusion, Gray-Scott), read round and round as a waveform. **Hear:** a tone that climbs its own overtones over some bars. **See:** spots that split.
- **Sound:** Pitch, Seed, Feed → Out. **Picture:** Feed, Seed at → Picture, Spots. **Lives:** sound. **More than a mapping:** a spot that splits doubles the waves per turn: an octave up. **Dull if:** it settles. In a quick test one spot became 2, 4, 6, then the ring was full and stopped.

### 12. Weave: a wavetable that is a cloth
- **State:** 64 rows of one wave each. **Hear:** Wavetable's sweep through the rows. **See:** the rows as woven stripes. Each beat the sound weaves in a row; an image can dye rows over it.
- **Sound:** In, Pitch, Row → Out. **Picture:** Dye (an image), Row → Picture. **Lives:** sound; dye arrives 20-60 ms late. **More than a mapping:** both planes write the same cloth. **Dull if:** most images make a harsh buzz. It is Scanner with a memory, so build only one of them.

### 13. Cloud: grains as points
- **State:** up to 64 grains over the last seconds of sound: place, pitch, size. **Hear:** a frozen, smeared version of what you played. **See:** a dot per grain.
- **Sound:** In, Freeze, Density → Out. **Picture:** Wind, Scatter → Picture, Density. **Lives:** sound. **More than a mapping:** barely. Grains do not affect each other, so this is a good granular module with a good display. **Dull if:** the picture is dust, whatever you play.

### 14. Attractor: a chaotic orbit
- **State:** one point on a chaotic path (Lorenz). **Hear:** slow, a restless modulation; fast, a rough drone. **See:** the butterfly. **Sound:** Rate, Kick → X, Y. **Picture:** Push X Y → Picture, Side. **Lives:** sound.
- **More than a mapping:** a push can throw it to the other wing, on both sides. **Dull if:** always the same butterfly, and at audio rate mostly noise.

**Dropped at the start.** Game of Life as drums: dies or freezes; Wildfire does it better. A water surface computed at audio rate: 1,000 points times 48,000 is far over the limit; Plate gets the sound cheaper. Two-dimensional reaction-diffusion or a camera as a rhythm source: pixels are late and land on frame edges. Painting a spectrum: pixels again, and Scanner covers it. An oscilloscope figure from two sounds: a visualizer. A sand-pile that avalanches: rhythm that never repeats is noise. Planets as polyrhythm: a Path with a circle.

## Ranking
1. **First set: Plate (tone), Wildfire (rhythm), Canyon (space), Path (performance).** They feed each other without glue: ears strike the plate, the plate's figure is the fire's ground, the dot is the canyon's mouth.
2. **Second set: Throat (filter), Tape (memory), Swarm (pad), Lattice (harmony).** Build Throat first: it is the cheapest and helps every tone the rack already has. Swarm and Lattice wait for a way to pass a whole chord.
3. **Later:** Fireflies, Web, Coral, Weave. **Never, unless someone falls in love:** Cloud, Attractor.

**The three pillars already drawn.** Shape stays the right thing to *build* first, because it is the smallest proof; Plate is the one I would rather *play*. Scanner and Weave are one slot. Collide loses its place to Wildfire: its hits are exact but do not keep a beat.

## Eight picture nodes to live with
| Node | Does |
|---|---|
| **Field** | Slow colour clouds; the ground everything stands on |
| **Ring** | Simple shapes: circle, bar, polygon; a hit makes it jump |
| **Warp** | Bends one image by the brightness of another (made for Plate's Height) |
| **Colour** | Turns light and dark into a palette you choose; keeps ten sources looking like one piece |
| **Composite** | Stacks images: add, cover, mask |
| **Feedback** | Trails: the last frame, moved, turned and faded |
| **Light** | Measures brightness in a box you place and gives a level; the honest way from pixels to sound |
| **Output** | The one end for sound and picture; already drawn as a pillar |

## Six plain wires that should be one gesture
Drag a jack, tap `V`, drop; or right-click an output and pick from "Use in the picture" / "Use in the sound".

- **Sound to picture:** ADSR `Out` to `Brightness`: a note lights up. Kick `Gate` to Feedback `Zoom`: the trail punches outward. Sequencer `Pitch` to `Hue`: a melody is a row of colours. LFO `Out` to Warp `Amount`, while it also moves the filter: both sway as one.
- **Picture to sound:** Light to SVF Filter `Cutoff CV`: a brighter picture is a brighter sound. Light to a VCA: cover the picture and the sound ducks. Both are slow moves, where 20-60 ms does not matter.

## Three small instruments (`I3-instruments.png`)
- **Ember.** Wildfire, Plate, Canyon; Clock, Sequencer, Kick, Mixer; Feedback, Composite. You touch a black picture, a fire starts, reaches an ear, and the plate rings. It burns out; you touch again, quickly, and it curls into a loop. The figure of the plate slows the fire, so each bell changes the rhythm of the next. After a minute you are gardening, not programming.
- **Signature.** Path, Canyon; Clock, Oscillator, Filter, VCA, ADSR; Feedback, Composite. One stroke is a two-bar melody. The voice stands where the dot is, so its echoes swing. With Fade up the line forgets itself and you must keep drawing. One finger, readable from the back of the room.
- **Choir.** Lattice, Swarm, Throat; Clock Div, LFO, Reverb; Field, Composite. A hum of 64 birds lands on D major, a third of them fly when the chord turns, and wind opens the throat from "oo" to "ah".

## What I am least sure of
1. **Path may only make scales.** Everything about it is right except possibly the tunes.
2. **Whether Ember's circle is musical.** The fire depends on the plate and the plate on the fire; it could be alive, or settle, or go out. Only a prototype tells.
3. **Four strong pictures in one frame.** Each looks good alone. Together they may be a mess; Colour and Composite carry more weight than this list suggests.
4. **Cost.** Plate per voice, Swarm at its limit and Canyon's 25 taps each look fine alone. Nobody has added them up, and every pillar runs twice during a crossfade.
5. **My simulations are drawings.** They show the picture and the hit times. I have heard none of this.
