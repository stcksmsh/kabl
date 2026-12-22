# First start, "what's new" and helper mode
**DECIDED** is the owner's answer. Everything without a mark is a PROPOSAL. Nothing is built, except where a line says "today" and names a file. This follows `d-planes/concept-v2.md`. There are no users yet. But V1 will probably ship before V2, so V2 must be ready for people who come from V1.

**One rule for all three:** only one of them speaks at a time. The order is first start, what's new, other one-time notes, hints. What has to wait, waits quietly.

## 1. The first start
DECIDED: kabl opens on a small finished piece built on Shape, with one thing to drag. It has a picture side already, so the switch and the steel are there. It is already playing, flat on Sound, with the picture running in Output. A card stands at the bottom right. It never covers the line, the picture or the thing it points at.

| Step | The card says | You do | You notice |
|---|---|---|---|
| 1 | "This is playing now. Hear nothing? Pick your output." | Pick output and keyboard, if needed | Sound and picture move together |
| 2 | "Drag this line." | Bend it and let go | Tone and picture bend with it |
| 3 | "One knob for both." | Turn the macro | Both change again |
| 4 | "Tap V to see what makes the picture." | Tap `V`, then `V` again | The columns stay, everything else changes |
| 5 | "Find more in Library. Signature is a good second one." | Open Library | |

- Step 1 has two small choices at the bottom: **Hints while I work: on / off** (DECIDED: on, unless you change it), and the button **Sound only**. "Sound only" turns on that setting and opens a sound piece with today's four steps. It hides `Add picture`, the `Picture` group and the picture lessons.
- `Skip` and `Esc` end the card for good. Learn always has it. Nothing is locked, and steps 2 to 5 move on by themselves when they are done.
- In the plugin there is no picture, so the card keeps to sound: steps 1 and 3, in words that fit a DAW. It never replaces the piece on the track.

## 2. "What's new" after an update
**DECIDED: when.** "When we want it to? You get an update window when we want, we can make it big/small dependent on the change". No version number decides this. Each release says for itself what it shows:
- `page`: the large page, once. One large picture, at most three points, one main button.
- `note`: a small card at the bottom right, once. One or two sentences, and `Show me` if there is something to show. `dot`: only a dot on the Help button.

**Where the line lives.** In a small file per release, `whats-new/2.0.0.toml`, with `show = "page"`, `"note"` or `"dot"`, and the words, the picture and the lesson for `Show me`. It is built into the program, as the lessons are today. A test fails when the current version has no such file, so somebody chooses every time and nothing opens by accident.
**If you skip releases,** kabl looks at all of them since your last start and shows the largest, the newest if two are equal. So a page is not lost when a small fix follows it. The others are under `All changes`.
**When it waits.** If kabl was started by opening a piece, that piece comes first, and the page or note waits behind the dot. In the plugin there is only ever the dot, because nothing may cover a DAW session. Help always has the page. Each `Show me` leads to the real thing in kabl and not to a web page.

**The page from V1 to V2** (`show = "page"`)
1. **"Your pieces are as you left them."** They sound the same, and opening one changes nothing in its file. What looks different is said plainly: wires have new colours, Rack is now called Patch, Sounds is now called Library, and zoom has moved to the bottom right corner.
2. **"There is a second side."** A piece can now have a picture, and you turn it over with `V`. DECIDED: `Show me` opens the real Shape piece at "Drag this line". If your own piece has unsaved changes, kabl asks first, as today.
3. **"Hints while I work: on / off"**, and beside it **Sound only**, for those who want kabl as it was.

**How a V1 user meets the second plane in their own piece.** They open it and find no switch and no steel, also if they add a Shape. The only new thing is the button `Add picture`. If they never press it, `V` does nothing and the piece stays a sound piece. If they press it, a `Field` appears in Output and the space turns over. The sound does not change, and one undo takes it all back. The file changes only when they save. The promise needs a proof. Before point 1 is written, a test renders the shipped V1 pieces in both versions and compares them. If a piece differs, the page names it.

**What Blender does.** I could not open Blender's pages: they refuse automated reading. This comes from excerpts in search results, so please check it by eye.
- Its [splash screen](https://docs.blender.org/manual/en/latest/interface/window_system/splash.html) shows a quick setup on the first start and after an update to a new version. At other times it offers New File, Open and "What's New", which opens the release notes. You can open it again from the Blender icon in the top bar. On that first start it also offers to [bring over preferences](https://docs.blender.org/manual/en/latest/getting_started/configuration/defaults.html) from the version before, because each version keeps its own folder.
- A [report](https://projects.blender.org/blender/blender/issues/104507) carries the title "New version does not prompt to load old settings if opening file directly". kabl has the same trap today (section 4), which is why the page waits behind the dot. What I take: one place for setup and news, easy to open again. What I change: the news leads into the program, and there is no import step, because V2 should read V1's settings where they are.

## 3. Helper mode
DECIDED: helper mode is one switch, on by default: **Hints while I work**. You choose it at the first start or on the "what's new" page, and change it in Settings at any time. When it is on, kabl watches for signs that you wanted something else, and then says one thing. When it is off, there are no hints at all. Lessons, Explain and error messages do not depend on it.

**The worked example: holding `V`.** A tap turns the space. A hold only looks, and letting go brings you back.
- *The sign:* you hold `V`, let go, land back where you were, and within 3 seconds turn over with a tap or the switch. Once can be chance. The second time in one session is the sign.
- *The hint*, beside the switch, after you have arrived: "Holding V only looks. A tap turns the space over. Do you want to stay on the other side when you let go?"
- *The buttons:* `Stay there from now on`, `Keep it as it is`, `Don't show this again`. The first one changes the setting and says where to find it.

**Gestures with a setting.** DECIDED: more than the held `V`, namely "the potentially confusing ones". The list is mine, and he confirms it later. A gesture belongs here when both ways make sense, people bring a habit or a different hand, and the piece itself stays the same.

| Gesture | Default | The other way | Why it deserves a setting | The sign |
|---|---|---|---|---|
| Letting go of `V` | Back where you were | Go on to the other plane | Both are natural, and it also helps slow fingers: tap and hold then end alike | See above |
| `Space` to peek | Works while you hold it | Tap to go, tap to come back | Holding a key while dragging needs two good hands | Held longer than 10 s, twice |
| Dragging a pillar | The first movement picks one direction | Free in both; `Shift` keeps one | A sideways slip moves both planes, so the default is the safe way. A steady hand is faster without it | `Shift` on three drags in a row |
| The mouse wheel | Scrolls; `Ctrl` + wheel zooms (as today) | Zooms; `Ctrl` + wheel scrolls | Picture programs often zoom, racks scroll. A strong habit | Scrolls there and back, then zooms, twice |
| Click on a ring, tag or card | Turns over and lands there | Only selects; double-click turns | Some want to read on without being moved | Turns back within 2 s, twice |

**Gestures I would refuse a setting**
- *Make room, and what gives way.* This is how a piece is laid out. The same piece must look the same for everybody.
- *Output moving by itself.* Dragging it once already decides it, per piece.
- *Where you are after dropping a crossing wire.* You choose it in the moment: `V` stays there, `Space` brings you back.
- *Editing in the tilt, or on a card.* Things there are too small to hit.
- *The 0.25 s of a tap, and the 0.3 s before far ends show.* If they feel wrong, we fix them for everyone.

**The other hints,** where nothing can be set

| The sign | The hint |
|---|---|
| Drag a knob or socket while tilted, twice | "Here you can only look. Tap V, or press B for both sides." |
| Drop a wire on empty space, twice, in a piece with a picture | "For the other side, keep the wire in your hand and tap V, or hold Space." |
| Try to turn a value on a far-end card, twice | "Cards are for reading. Hold Space and turn it there." |
| Press `V` three times in a sound-only piece | DECIDED, and the key itself still does nothing: "This piece has no picture side yet. Add picture is up here." |

**What makes a good hint.** It follows something you did, never a timer. It says what happened and what the other way is. It never does anything by itself. If a wish can be a setting, it offers that setting; if not, it teaches the gesture. A new hint needs a real case first, noted in `docs/confusions.md`.
**So that it never nags** (the numbers are my guesses, to be tried)
- One hint at a time, at least 10 minutes apart, at most three in one session. A hint you ignore fades after 12 seconds. After being shown twice, it never comes back, also without a click on `Don't show this again`.
- Never in Perform, while recording, while a lesson card is open, while a key or the mouse is held, or on the second display. It takes no click and no key away from what you are doing.
- If you click `Don't show this again` on three different hints, the next line asks once whether to turn all hints off. Settings has `Show all hints again`. The counts stay on your computer.

## 4. What exists today, and what to reuse
| Today | File | Use it for |
|---|---|---|
| The start patch opens and plays, with lesson 00 on a card, once per profile | `crates/ui/src/first_run.rs` (`open`, `plugin`), `lessons/00-start-here.toml` | The first start. Swap the patch and the steps. The words "teal arc" must go anyway, since colours change |
| The card: bottom right, leaves the rack usable, has the output and keyboard choice | `crates/ui/src/lessons/card.rs` | Steps 1 to 5, `Show me`, and the small note |
| Lessons as data, with checks for "the user did it", and plugin texts | `crates/ui/src/lessons/mod.rs` (`Cond`), `run.rs`, `crates/ui/build.rs`, `docs/learning/LESSON-FORMAT.md` | The steps, and the way to build in the release files. New checks are listed in `concept-v2.md`, section Learning |
| "Seen" marks: `first_run_done`, `store_note_seen`, lesson progress | `crates/ui/src/library.rs` (`Prefs`, saved in `library.json`) | Last version seen, hints shown, hints switched off |
| Choices such as theme and devices | `crates/ui/src/style/load.rs` (`Prefs`, saved in `settings.toml`) | Hints on or off, Sound only, the five gestures |
| A one-time window with a "seen" mark | `crates/ui/src/store.rs` (`note`) | The pattern for the "what's new" window. It also opens over the first card today, so it must join the one order above |
| Small messages that stay until closed | `crates/ui/src/kit/g4.rs` (`Toast`, `Sev::Info`) | The look of a hint, with its own place beside the thing it is about |

**Really new:** the release files, the order of who may speak, the "what's new" page, and a short memory of gestures for the signs. The lesson checks look at the piece and the view as they are now, so they cannot see "held, came back, turned at once". Three things to know when building:
- kabl does not store which version ran last. A profile with `first_run_done` and no version comes from V1, so V1 needs no change for this.
- `first_run` starts the first lesson marked as a card. A second card lesson needs to be chosen by its id.
- `first_run::open` is skipped when a piece is named at the start (`crates/ui/src/app/startup.rs`). The "what's new" check must not sit inside it.

## 5. Questions only you can answer
1. **The five gestures with a setting.** *Take all five. If you want fewer, strike the click on a ring first; it is the weakest case.*
2. **The gestures without one.** *Agree to the five refusals. Every setting makes help and lessons harder to write.*
3. **May V2's page open over the start piece while it plays?** *Yes, and the sound goes on. Closing the page should not feel like starting again.*
