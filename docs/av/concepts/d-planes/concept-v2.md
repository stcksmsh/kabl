# Concept D, version 2: the design as decided
`concept.md` stays as the record of the first proposal. Where the two differ, this file counts.
- **DECIDED** is the owner's decision (`../../STATE.md`). **PROPOSAL** is the designer's, and he may change it. **FACT** was read in the code or measured on the prototype. A mark on a heading or lead line covers all points under it.
- Two throwaway examples exist: `planes_proof` (the views by hand, dummy modules, before P3 was chosen) and `shape_proof` (one line heard and seen). A third, `columns_proof`, is being built to try P3. Nothing else here is built, unless it says "today".
- **DECIDED.** There are no users yet, so "it changes what people are used to" is never an argument against a point in this file.
- **DECIDED.** Colours: C2c, "wires wear their side". Module families have no colour. `colours/colours.md` holds the details; they are not repeated here.

## The idea in three sentences
Sound and picture are two parallel planes in one space, and you turn the space over to work on the other one. Some modules are pillars: one module with one state that stands in both planes. Left to right is the same on both, so what you remember about where things are still holds after the turn.
- **DECIDED.** The working sentence: "One instrument you can learn: bend the line and you hear it, play a note and you see it move."
- **DECIDED.** "One program", "not video bolted on top as a visualizer". It is for the owner first ("Its for ME primarily"), then for synth and modular players.

## The space and how you move in it
- **DECIDED.** The top bar has a switch with two sides: **Sound | Picture**. It shows only in a piece that has a picture side (see Audio only).
- **DECIDED.** Tap `V` to turn the space over, in about 0.4 s, through a short tilt. Hold `V` to stay tilted and look; nothing can be edited there. Let go and you are "Back where I was: a tap turns, a hold only looks".
- **DECIDED.** `B` opens a flat split with both planes editable. Hold `Space` to peek at the other plane at working size, also with a wire in the hand.
- **FACT.** In the prototype the tilt brings sockets 27 px apart down to 10 px, and knob values cannot be read. That is why it is only for looking.
- **PROPOSAL.** The turn starts as soon as `V` goes down. Let go within 0.25 s and it runs on to the other plane. Later than that it was a look, and the space tips back. While you hold, a click on a thing lands you on it, and you stay there. The time has to be tried by hand.
- **DECIDED.** Letting go of `V` becomes a setting, and so do a few other gestures that could go either way. **PROPOSAL.** The list of five is in `../first-start.md`, section 3.
- **DECIDED.** Pillars stand still in the turn. **PROPOSAL.** With shared columns this is true of their columns and posts. A pillar itself may slide up or down its post, because its height is free on each plane. Only the selected pillar stands quite still: it keeps its height on the screen, and the view moves around it.
- **PROPOSAL.** The planes tip straight back, so all posts stay upright. The prototype also leans them sideways; that would slant every post whose ends stand at different heights. With reduced motion on, the turn is a cross-fade.
- **PROPOSAL.** Zoom and left-to-right scroll are shared; each plane scrolls up and down by itself. There is one undo for the whole space. If it changes only the plane you do not see, a note says so: "Undone on Picture: moved Field".

## Pillars
- **DECIDED.** A pillar is one module with one state that stands in both planes: "A pillar doesnt necessarily need to `make or take on both planes` ... it could just as easily have audio input then audiovisual output". So builders ask two things: is there one state, and a presence on both sides? An ADSR stands on Sound only. It is a plain module, and a wire takes its signal across.
- **DECIDED.** There is one Output pillar: sound and picture end in the same place. Macros are the thinnest pillar: a place on both sides and no joint computing. All they share is the value under your hand.
- **DECIDED.** A push on Shape bends the lines of all voices that are sounding, so a chord moves as one under your hand.
- **DECIDED.** Shape comes first. In a blind clip he picked the true line and noticed the one that was 100 ms late, so sound and picture must be tightly coupled. Then Path and Canyon, then the factory piece Signature. Instruments are pieces made of pillars, "composite audiovisual patches ... not standalone modules", so you can open one and take it apart.
- **PROPOSAL.** What the first three hold (ports are in `concept.md` and `ideas/ideas.md`):

| Pillar | The one state | You hear | You see |
|---|---|---|---|
| **Shape** | A closed line that springs back | The line, read round and round | The line |
| **Path** | A drawn line and a dot running along it | A note where the dot crosses a note line | The line, lit behind the dot |
| **Canyon** | The last 4 s of sound, four walls, a mouth, an ear | Echoes timed by distance | Rings that travel and bounce |

- **PROPOSAL.** Every pillar has a steel cap with its name, a core with the shared state and shared knobs, a band that names the side, and a face for this plane only. Cap, core, width and height are the same on both planes. In a sound-only piece there is one plane, so nothing is steel: Shape, Macros and Output are ordinary panels. Pillars stay few: steel means something only while it is rare.
- **PROPOSAL.** Shape has one input called Push, where the first concept had two. The wire decides whether it is late. The state lives with the sound and the picture draws a copy (`../../PILLARS.md`). If the picture stops, the sound plays on.

## Crossing wires
- **DECIDED.** A wire that crosses shows a steel ring on the socket, and the ring names its source. There are no fixed eyelets on the rail any more.
- **PROPOSAL.** Both ends have a ring. The receiving end says `from ADSR Out`, with a small live meter. The sending end says `to Field Brightness`, or `to 3 places`. On Picture this stands in the socket's row. On Sound it stands in one strip on the rail below, one tag per jack, so tags never cover jacks.
- **PROPOSAL.** Three ways to make one: drag, tap `V`, drop; or drag, hold `Space`, drop, and let go to be back; or, with one hand, right-click an output and pick from "Use in the picture" or "Use in the sound". Sockets that fit light up, and the other side tries the wire before you drop it.
- **PROPOSAL.** A wire from picture to sound says that it is late: `64 ms late`. A plain number is less late than one measured from the image; both delays are still estimates. Where such a wire is drawn, it is drawn as beads.
- **PROPOSAL.** A wire that stays on one plane has no ring, also when it ends at a pillar. A folded box keeps one named jack or ring per signal type; today all its cables leave from one point. At first a box holds modules of one plane and no pillars.

## Where things stand (P3)
- **DECIDED.** Pillars share columns: left to right is the same on both planes, up and down is free on each. A bar with the pillars' names, and their posts, stay still when you turn.
- **FACT.** Today's rack allows gaps, and pushes a module right when it overlaps its left neighbour. That push would move a pillar, so it must change. The prototype keeps pillars at one fixed spot, so nobody has tried P3 by hand yet.
- **DECIDED.** Two rules are tried in `columns_proof` before they go into the product. **Make room:** a full row makes the whole space wider. **Output** moves by itself until he drags it.

**PROPOSAL for the details below.**
- **Getting a column.** `A`, "shape", Enter: a steel outline follows the pointer, and where you click is the column, snapped to the rack's grid. The height on the other plane is chosen for you. On Sound it is the first row with room there, or a new row. On Picture it is the nearest free height. **Output** stands at the right end, just past the last thing on either plane. It is the only pillar that moves by a rule, and only until it is dragged once.
- **Dragging up or down** moves this side only: another row on Sound, another height on Picture. Only a full row can widen the other plane too (see make room). **Dragging left or right** moves the column on both planes. The first movement picks the direction; `Shift` frees both. Dragging the name in the bar only moves the column.
- **What gives way.** On Sound, modules slide sideways and each keeps its side of the pillar. On Picture, nodes step up or down. The order from left to right never changes by itself; only your own drag can change it.
- **The preview.** Outlines show the new places on the plane in front. A line at the pointer tells the rest: `Picture: Field and Ring step down`. Hold `Space` during the drag to see it. `Esc` cancels, and one undo takes back both planes.
- **Rows around a pillar.** Modules first use up the free rail in front of it, and never jump over it. Extra controls that you open for a moment lie over the neighbours and move nothing. A module dropped onto a pillar lands on its nearer side.
- **Two pillars in one column** are fine if they do not touch on either plane: different rows, different heights. The bar has two lines for them. With three or more, the second line says `2 more` and a click lists them.
- **The bar when zoomed out** keeps its height and text size. A name that does not fit runs on over free bar, then becomes the short name, then a steel mark with the name on hover. The selected pillar shows its full name. Pillars outside the window are counted at the ends.
- **The open risk: columns must move as a patch grows.** The rule to try is **make room**, like inserting a column in a spreadsheet. If a row is full in front of a pillar, that pillar and everything that starts at its column or further right, on both planes, moves right by exactly the missing width. All of it moves together, so nothing collides and no order changes. The preview shows it, and it is part of the same undo.
- **The price** is a wider patch with gaps in other rows. The command `Close gaps` takes out strips that are empty on both planes. Make room does not cure a pillar that is early in the sound and late in the picture. For that you drag its column, or live with a wire that runs backwards.
- **The test in `columns_proof`:** he grows a patch from 2 to 10 pillars, and we count how often he has to move a column. More than two or three times (my guess at a limit), and we look at P3 again.

## Seeing the other plane
- **DECIDED.** Nothing of the other plane shows dimmed behind the front one. Only the far ends of what you point at or select appear.
- **FACT.** In the prototype a far module drawn at its true place stood over the selected one, and both were hard to read.
- **PROPOSAL: far ends are cards on a shelf.** Each is a small solid card with name, live picture or curve, socket and value. The shelf runs along the bottom edge of the canvas, and each card stands in its true column. If the selected module is down there, the shelf goes to the top. So a card never covers what you selected.
- **PROPOSAL.** A module shows the far ends of its crossing wires; a pillar shows what is plugged into its other side. Resting the pointer for 0.3 s does the same as selecting, until you move away. Cards that would touch move along the shelf, and past six the last one says `4 more`. Point at a card and one line joins it to its ring. Click it to turn over and land there. Cards are for reading, not editing. With nothing selected the canvas is clean.
- **PROPOSAL: the right tool.**

| Tool | When | What you get |
|---|---|---|
| Card | "Where does this go, and what is it doing?" | A glance, nothing to press |
| Peek, hold `Space` | One quick thing over there: drop a wire, turn a knob | Full window, same zoom, back when you let go |
| Turn, tap `V` | You will stay there for a while | Full window |
| Split, `B` | You go back and forth: many crossing wires, lining up columns | Both flat, Picture above Sound, columns lined up |

- **PROPOSAL: at 1280x800 Peek is the normal tool.** Split leaves about 335 px per half (my arithmetic), just less than one rack panel at full size. So it opens at about 90 %, one row per half, with values still readable, and the drawer closes. It never zooms out to fit, and each half scrolls up and down by itself.
- **FACT.** One full-size rack row per half was measured at 1440x900. With a whole patch in view, the small one was at 47 % and the big one at 24 %.

## Names
**PROPOSAL for the whole section.** FACT: today one module can go by four names, and on the rack all modules of a kind read the same. `VCA (1)` and `VCA (2)` are numbered by place, so moving one can swap the numbers.
- Every module, box and pillar has one name, such as `Bass filter`. It is printed on the panel, cap and name bar, and used in tags, cards, the drawer, Perform, Explain and lessons.
- A new module gets the plain name, or the next free number: `Filter 2`. The number never changes by itself. Double-click the name to change it. A name is used once per piece; a taken one gets a number. Old pieces get their names on opening, by today's order, and keep them from the next save.
- A far end is written as name, then socket: `Bass filter Cutoff`. A thing inside a folded box goes by the box: `Drum kit Kick`. No text may name something you cannot find on the screen.

## Bars and drawer
**PROPOSAL, except the Sound | Picture switch and the words Patch and Library.**

| Place | Has | Loses |
|---|---|---|
| **Top bar** | Piece name, Patch / Perform / Library, **Sound / Picture** with a small split button (in a sound-only piece `Add picture` stands there), Add, undo, Save | Zoom, cable view, the `Behind` slider |
| **Name bar**, below it | The pillars' names, two lines, only in a piece with a picture | |
| **Corner of the canvas** | Zoom, fit and cable view, where they act | |
| **Drawer**, one page | The selected thing | Five tabs, and the icon rail that repeats them |
| **Help button**, piece menu | Learn and Help; Compare goes to the piece menu | |
| **Status bar** | Sound meter, picture live / black / stopped, "Why no sound?", "Why is it black?" | |

- **DECIDED.** "Sounds" becomes **Library**, because `Sounds` and `Sound` would stand side by side. "Rack" becomes **Patch**, because Picture is not a rack.
- The drawer reads: name, own controls or editor, **Comes in**, **Goes out**. Crossing wires come first, each with an on/off switch. A pillar has the groups Both sides, Sound, Picture. With nothing selected it lists all wires by module, crossing ones first.
- With Output selected the drawer holds the display and recording. DECIDED: recording video with sound, with picture size and frame rate settings, comes before anything public.

## Perform
- **PROPOSAL.** The planes fold away and the pillars become the big controls. Pads and knobs grow to fill the page. The picture has its own area, which shrinks to a small monitor when a second display shows it. Pinned knobs come from either plane, and crossing wires can have a switch.
- **DECIDED.** How two pieces crossfade stays open until Signature exists. Then both ways can be tried with a real piece. **PROPOSAL** for both: each piece keeps its one Output, and one fader above the pieces moves sound and picture together.
- **PROPOSAL, way 1: two decks.** Both pieces run during the fade and both can be played. It costs the full sound and picture load of both. FACT: `../../PILLARS.md` cites one dense plugin session that already took 5.49 ms of the 5.33 ms it had. The picture load is not measured.
- **PROPOSAL, way 2: the tail (cheaper).** Only the new piece runs. The old one stays as a loop of its last two bars and a still of its last picture. You can no longer play it, and a long fade sounds like a loop.

## Audio only, and how a picture comes in
- **DECIDED: the rule for the switch.** It stands for a "functional or in the intentional process of becoming functional video side": a picture side that works, or that someone is building on purpose. A pillar alone does not bring it. Output and Macros "don't count on their own".
- **DECIDED.** Before that `V` does nothing, and a visible button, `Add picture`, adds the picture side. It puts in one `Field`, wired into Output, so the first thing you see is a moving picture and never a black one.
- **DECIDED as a working rule.** Shape in a sound-only piece does not bring the switch; only `Add picture` does. Until then Shape is an ordinary oscillator. He judges this again in the first playable build: "I feel like its either or, or somewhere in between... Unsure".
- **PROPOSAL: what "somewhere in between" could be.** Three ways, and in none of them does the switch come by itself:
  1. Shape's own panel offers `Show its picture side`. It does what `Add picture` does, but wires Shape's line into Output in place of `Field`.
  2. `Add picture` stays the only way. In a piece with Shape, a line after the first press offers `Put Shape's line in the picture`, one click.
  3. The first time you add a Shape, the `Add picture` button is marked once: "Shape has a picture side too".
- **PROPOSAL: a picture side is something a piece has or has not.** `Add picture` turns it on. It stays on when you delete the last picture module, because you may be about to add another. `Remove picture` in the piece menu takes it away with its modules and wires, as one undo step.
- **PROPOSAL: picking a picture module from the Add list** of a sound-only piece is the same as pressing the button, with that module in place of `Field`. Nobody picks one by accident.
- **PROPOSAL: the button** stands in the top bar, where the switch will be, and becomes the switch when you press it. The space turns over, slowly enough to follow. You land on Picture, with Output at the right and `Field` beside it. A line under the switch says "This is the picture side. Tap `V` to go back." The sound does not change, and it is one undo step.
- **PROPOSAL: steel arrives with the picture side.** At that moment every pillar in the piece gets its steel cap, and the name bar and posts appear. The panels keep their place and width, so nothing in the rack jumps. Only Output grows, and it stands at the right end. Shape now also stands on Picture, not wired yet.
- **PROPOSAL: the setting "Sound only"** hides the button, the `Picture` group in the Add list and the picture lessons. A piece that has a picture side still opens complete, with its switch.
- **PROPOSAL.** A sound-only piece also has no name bar, post, ring or shelf. `B` and holding `Space` do nothing, and the picture program does not start.

## Learning
- **DECIDED.** The first minute is a finished piece with a picture and one thing to drag that changes both. It is a small piece built on Shape. Signature is the second thing people open. V2 has learning elements like V1.
- **PROPOSAL.** The first start, the screen after an update and helper mode are in `../first-start.md`. The first piece opens flat on Sound, with the picture in Output. Drag the line, and tone and picture bend together; turn one macro; press `V`. No wires yet.
- **PROPOSAL: how the first piece is built.** By the same rule as every piece: its maker pressed `Add picture`, so it is saved with a picture side. `Field` is the ground, Shape's line lies on top of it in a `Composite`, and that goes into Output. So the switch, the steel and the line in Output are there from the first second.
- **PROPOSAL.** Three sentences carry the rest. Steel is one thing you can hold from both sides. Left to right is the same on both sides. `V` turns the piece over. Black must mean a dark picture, so an Output with nothing plugged in says "Nothing plugged in". "Why is it black?" checks both planes.
- **PROPOSAL: what the lesson engine needs** (from `learn/learning.md`, fitted to P3):
  1. Marks on things on the other plane, shown as a far-end card with "turn over with V". Marks on a name in the bar, a ring and a card.
  2. A second mark, "look here", beside "do this here". Lines for `listen` and `look`, and a text that appears after a guess.
  3. One field for "make this wire", also across planes; the mark moves on with the hand. A field for the plane in front at the start.
  4. New checks: plane in front, tilt held, line dragged, picture not black, picture on a display, wire switched, Explain opened on a wire.
  5. A card that keeps clear of its own marks, printed names in the text, and a test that fails when a lesson points at something that cannot be shown.

## What the patch must store
**PROPOSAL, a list for the engineers.**
1. Whether the piece has a picture side: one yes or no. It cannot be worked out from the modules, because a Shape may stand in a sound-only piece, and a new picture side may be empty. The plane of each module; its kind may be enough to tell.
2. For a pillar: one shared column, a row on Sound and a height on Picture. Today a module has one x and one y, so this is one value more. Also whether Output still follows its rule. The width must be the same on both planes, and no view setting may move the column; today a panel's width can depend on view settings.
3. One name per module, box and pillar. Modules can already carry text labels today.
4. Picture nodes with kind, settings and position. Pillars with settings and what you made by hand (Path's line, Canyon's walls), not the motion of the moment.
5. Crossing wires as ordinary wires with amount, range and on/off, and the side of a pillar each end is on. From picture to sound also the fixed delay, and the stored value to use when no picture runs, as in the plugin.
6. Perform pins, scenes and macros that reach picture settings and wire switches. One history for both planes, with a pillar move or a make room as one step.
7. Pieces made in V1 open in V2 with the same sound, because V1 will probably ship first. Opening one changes nothing in its file. The other direction, V1 opening what V2 saved, is not needed.
8. Not in the piece: plane in front, zoom, scroll, split, selection, display and recording settings. The order of pieces and the crossfade belong to a set list above them.

## Keyboard and mouse
**DECIDED:** `V`, hold `V` and letting it go, `B`, hold `Space`. **PROPOSAL:** the rest. FACT: `V`, `B`, `1` and `2` are free in today's editor, and none plays a note. `Space` previews in Sounds and types in text fields; both stay.

| You do | It does |
|---|---|
| Tap `V` / hold `V`, let go | Turn over / look at the tilted space, back where you were |
| Hold `Space` / tap `B` | Peek, also with a wire or pillar in the hand / split on and off |
| `1`, `2` / `A`, `Del`, `Esc`, `Ctrl+Z` | Sound, Picture / add, remove, cancel, undo |
| Drag a pillar up or down / left or right | This side only / its column on both planes |
| Drag, click, double-click a name in the bar | Move the column, select, bring into view |
| Click a ring, a tag or a card / right-click an output | Turn over and land there / "Use in the picture", "Use in the sound" |
| Wheel, drag on empty space, `Ctrl` + wheel | Scroll, move, zoom |

## The plugin
- **DECIDED.** In a DAW the sound half plays, wires from the picture hold a stored value, and the panel says "The picture needs the kabl app".
- **PROPOSAL.** The stored value is the knob's own setting in the piece, so a bounce sounds the same every time. The panel has no switch and no `Add picture`. A pillar shows its sound side, with its core moving.

## What is still open
1. **Crossfade between two pieces.** Waits for Signature. *Then try the tail first, and measure two copies of Signature before any work on decks.*
2. **Shape in a sound-only piece.** Judge the working rule in the first playable build. *If you miss something, take the first way in between: `Show its picture side` on Shape's own panel.*
3. **Picking a picture module in a sound-only piece.** You said only `Add picture` brings the switch. *Let the pick count as pressing it. Otherwise the module has no place to stand.*
4. **Does the picture side stay when its last module is deleted?** *Yes, until you choose `Remove picture`.*
5. **The five gestures with a setting,** in `../first-start.md`. *Confirm or strike.*
6. **Make room, and Output moving by itself.** *Judge both in `columns_proof`.*

## What changed since the first concept
- "Both" left the switch, and the tilt became the turn. `Behind` and the dimmed plane are gone; far-end cards replace them.
- Pillars share a column, no longer an exact spot. New: the name bar and the posts. Eyelets became rings on sockets.
- The test for a pillar is one state and a presence on both sides. Path and Canyon come next, in place of Scanner and Collide. One name per thing, one page in the drawer, and `64 ms late` where it said `+64 ms`.
- Changed on 12-22 after his answers: letting go of `V`, the plugin, the first piece, the colours, and `Add picture` as the only way to a picture side.

## Mockups to redraw once the colours are refined
| File (1440x900 unless noted) | Must show |
|---|---|
| `v2-1-sound`, `v2-2-picture` | One piece from each plane: name bar, posts, named rings, nothing dimmed. A pillar slides, the columns do not |
| `v2-3-turn` | The held tilt: upright posts, names, no controls |
| `v2-4-far-ends` | A selected ADSR with two cards on the shelf, one of them pointed at |
| `v2-5-peek-wire`, `v2-6-split` (1280x800) | A wire in the hand with fitting sockets lit; one rack row in the lower half |
| `v2-7-move-pillar`, `v2-8-make-room` | A sideways drag with its preview; a full row before and after, on both planes |
| `v2-9-dense` | 27 sound modules and 10 pillars zoomed out: short names, `2 more`, two in one column |
| `v2-10-pillar`, `v2-11-drawer` (1280x800) | Shape from both sides with one Push; the one-page drawer on a pillar, and the new top bar |
| `v2-12-perform` (1280x800), `v2-14-first-minute` | The picture area, no crossfade yet; the Shape piece with its card and the "Sound only" button |
| `v2-13-sound-only`, `v2-15-add-picture` | A sound-only piece with a Shape and the button, no steel; the same piece just after the press |
