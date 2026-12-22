# Where do the pillars stand?

**The problem.** In concept D a pillar has one position for both planes. The sound plane is a rack (rows, fixed height) and the picture plane is a free graph, so two layouts pull on that one position.
With three pillars you can place them by hand. With ten, tidying one plane untidies the other.
On a full rack the other plane also disappears behind the panels, and things stand "behind" each other by chance.

**How to look.** Start with `compare.png`. Then open `Pn-sound.png` and `Pn-picture.png` and flip between them. The patch is the same everywhere: 27 sound modules, 10 pillars, 12 picture nodes, 12 through-wires.
Nothing here is built: no pillar, picture plane or tidy command exists today.
The numbers are measured on these mockups. I placed every layout by hand, once, so read small differences as noise. "Wire length" is relative to P5, where nothing holds either plane back; on the picture side it leaves out the through-wires, which finding 1 covers.

**What today's rack does** (`crates/ui/src/rack/mod.rs`, `layout`). Each module keeps its own row and place in the row. Gaps are allowed. A module that overlaps its left neighbour is pushed right. So `concept.md` is not quite right that rows pack left: only the push can move a pillar, and the rack must learn to push around pillars in P2 and P3.

## Two findings that hold for every solution
1. **Fixed eyelets cost more than fixed pillars.** Keeping the 12 through-wires at one spot on both planes (P2, P4) adds 0.8 to 1.5 times the length of all other wires on the picture plane. P3 and P5 drop that rule: the steel ring sits on the socket and the row names its source (`Drift  LFO 2`). You named pillars as the things that go from plane to plane, not wires. P2 and P4 could use the ring too.
2. **Do not show the other plane dimmed.** On a full rack it is hidden, and what shines through is chance. All mockups have `Behind` at zero. Show only the far ends of the thing under the pointer. The pillars, the names on their bands and the tags say the rest.

## P1 Pillar row
**Rule:** everything that crosses stands in one steel row, the same on both planes; below it each plane is laid out as it likes.
- **Drag a pillar:** it changes place within the row, on both planes. It cannot leave the row.
- **A rack row repacks:** no pillar is touched. **Tidy one plane:** the other does not change at all.
- **The flip:** the top quarter stands perfectly still, with the same words on it; everything below changes.
- **At this size:** ten pillars fill 81 of 96 units, so the row is nearly full; about the twelfth pillar needs sideways scrolling. The 12 through-wires fit in one strip.
- **Cost to the rack:** one row of height that stays on screen while the rest scrolls. Placement code hardly changes.
- **For a learner:** "What is in the steel row is on both sides."
- **Weakness:** the longest wires by far (sound 1.70, picture 1.48), because a pillar can never stand beside what it is wired to. It is also the least like your picture: a shared shelf rather than pillars among the modules, close to the bridge of concept B.

## P2 Short lean
**Rule:** a pillar's two ends may stand up to one panel apart; the lean is drawn, and past that length one end pulls the other along.
- **Drag a pillar:** this end moves and the lean grows; at full length the other end follows.
- **A rack row repacks:** a pushed pillar leans a little more. Only at full length does the picture plane change. **Tidy one plane:** each pillar goes as near its best spot as the lean allows.
- **The flip:** 7 of 10 pillars shift, by up to 140 px. A ring shows where the other end is.
- **At this size:** laid out separately (P5), only 2 of 10 pillars land within one panel of their other end. The lean hides small conflicts, not real ones.
- **Cost to the rack:** gaps, a push that knows about pillars, and one more kind of line to draw.
- **For a learner:** "A pillar can lean a little."
- **Weakness:** "almost the same place" is harder to trust than "the same" or "not the same". Leans add clutter exactly where the patch is dense.

## P3 Shared columns (recommended)
**Rule:** both planes share left to right only; up and down is free on each, so a pillar slides along its own steel post when you flip.
- **Drag a pillar:** up or down moves this side only. Left or right moves both, with a preview of what gives way on the other plane, as one undo step.
- **A rack row repacks:** modules pack around pillars. A pillar is never pushed sideways; a module that would hit one opens its extra controls over the neighbours instead. **Tidy one plane:** modules and nodes move freely, pillars change row or height, and the other plane does not change.
- **The flip:** the bar with the pillars' names and the posts stand still; the pillars slide up or down. In the mockup 5 of 10 move, four by 45 px or less and Scanner B by 126 px. In a real patch it can be the whole height.
- **At this size:** both planes stay close to their free layouts (sound 1.15, picture 1.01). The bar has two lines, so two pillars can share a column; a third needs another line.
- **Cost to the rack:** small gaps in front of pillars (four in the mockup, plus open rail before the two at the right end), a narrow bar under the toolbar, and packing around fixed columns.
- **For a learner:** "Left to right is the same on both sides; up and down is not."
- **Weakness:** a rack reads like text, row after row, while a graph reads once from left to right. A pillar early in row 3 may belong late in the picture. Someone has to choose the column, and my layout works because I knew both sides beforehand. A patch that grows bit by bit will need columns moved now and then.

## P4 No rack
**Rule:** the sound plane becomes a free canvas too; both read left to right, so one order can suit both and a pillar stands in one spot.
- **Drag a pillar:** it moves on both planes, and things in the way step aside on both.
- **A rack row repacks:** there are no rows. **Tidy one plane:** pillars must stay, so only a tidy of both planes at once gives a really clean result.
- **The flip:** pillars and eyelets stand perfectly still.
- **At this size:** it fits, but the sound plane is the hardest of the five to read (`P4-sound.png`), with wires 1.21 times as long.
- **Cost to the rack:** the rack itself. Gone are rails, equal heights, "a module is always in a row", lanes between rows for cables and tags, and the look you approved. Existing patches would need a new layout.
- **For a learner:** "Both sides are the same kind of canvas."
- **Weakness:** it pays the highest price and solves half: two graphs with different wiring still want different orders. It also gives up "audio is `synth` like".

## P5 Own places
**Rule:** each plane keeps its own positions; when you flip, the pillar you hold stays under your hand and the others glide to theirs.
- **Drag a pillar:** only this side moves. **A rack row repacks, or you tidy one plane:** the other plane does not change.
- **The flip:** the view shifts so that the pillar you hold (or the last one you touched) stays still. Here eight of the other nine glide, 420 px on average and 860 px at most. Circuit tools link a schematic and a board this way: two layouts, one selection.
- **At this size:** the best layout on both planes and the shortest wires. But the view shift pushes about 6 of the 22 things on the picture plane off screen, depending on what you hold.
- **Cost to the rack:** none.
- **For a learner:** "Hold a pillar and turn the space around it."
- **Weakness:** nothing has a shared place any more. Seen tilted, the pillars become a heap of slanted sticks, and it comes closest to the two separate tabs you turned down in concept A.

## Comparison
Verdicts are my judgement; numbers are from the mockups.

| | P1 Pillar row | P2 Short lean | P3 Shared columns | P4 No rack | P5 Own places |
|---|---|---|---|---|---|
| Stays tidy with 10 pillars | Yes, always | Partly | Mostly; columns need care | Only both at once | Yes, always |
| Flip reads as one space | Yes, but only the top row | Nearly | Yes; posts still, pillars slide | Yes, fully | Weak: one still point |
| Wire length, sound / picture | 1.70 / 1.48 | 1.13 / 1.09 | 1.15 / 1.01 | 1.21 / 1.00 | 1.00 / 1.00 |
| Cost to today's rack | One row of height | Gaps, leans | Small gaps, a thin bar | The rack | None |
| Learnable in one sentence | Yes | Yes, but "how far?" | Yes | Yes | Yes |
| Works at 1280x800 | Tight: about 2.7 rack rows left; needs folding to caps | As today | As today, minus the bar | Worse: needs the most room | As today, but more goes off screen |
| Build effort | Small | Large | Medium | Largest | Smallest |

At 1280x800 no version of this patch fits in width: the smallest zoom today is 50 %, which shows about 2560 of its 2900 px. I did not draw that size.

## Recommendation
**P3, with steel rings on the sockets for through-wires.** It is the only one that keeps the rack, short wires and pillars standing among the modules at the same time. It keeps what a hand remembers when the space turns ("the Shape is over there on the right") and gives up only the direction in which the two planes really disagree.

**Runner-up: P1.** Choose it if "nothing that crosses ever moves" matters most. It is simple, predictable and cheap, and it is the safest with twenty pillars. The price is long wires and a shelf instead of pillars.

P5 is a good first step on the way: it is the least work, and its "the pillar you hold stays still" is also worth having in P3, for the up-and-down slide.

**The question only you can answer:** when you flip, must a pillar stay *exactly* where it is, or is it enough that it stays in its column and slides up or down? If exactly, take P1. If the column is enough, take P3.

## Before building
- Try it with a hand: grow a patch from 2 to 10 pillars in P3 and count how often a column has to move. That is the one thing these stills cannot show.
- Not drawn: 1280x800, the drag and its preview, P1 folded to caps, 100 % zoom, the light theme.
