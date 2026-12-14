# Lantern operator guide

How to install, run and configure the Lantern desktop app. The
[README](../README.md) is the short version; the engine on its own is in
[ENGINE.md](ENGINE.md), and the design in [ARCHITECTURE.md](../ARCHITECTURE.md).

## Run the app

Linux builds are attached to each
[release](https://github.com/AlenEngineer/lantern/releases). Building from
source needs Rust 1.100 or newer. Either way, the app needs GStreamer with
its base and good plugins (and `gst-libav` for H.264), and `pdftoppm`
(poppler) for PDFs. YouTube videos play in YouTube's own player, which
`lantern-web` (built and shipped beside `lantern`) shows in a window of its
own over the stage: on Linux it needs WebKitGTK 4.1 (`webkit2gtk-4.1`), and
on Windows the WebView2 that Windows 10 and 11 come with. `yt-dlp` is only
needed if you choose it in Settings → YouTube. Showing PowerPoint files
needs LibreOffice as well.

A PowerPoint file (`.pptx`, `.ppt`, `.ppsx`, `.pps`, or LibreOffice's
`.odp`) is shown as slides you step through, like a PDF. LibreOffice turns
it into one the first time it is shown, which takes some seconds, and
Lantern keeps the result until the file changes. Each slide is a picture
of how it ends: animations and transitions don't play. Fonts the computer
doesn't have are replaced, so a deck made elsewhere can shift a little; a
PDF exported from PowerPoint itself is always exact.

A `.pptx` also says what each slide plays or links to. When the slide on
stage has a video or a sound kept in the deck, a YouTube video or a link to
a picture, a button for it appears under the slides (**On this slide**). It
shows on stage in the deck's place (a sound plays over the slide); from
there Next goes on to the following slide and Prev goes back to the one it
was on. Links to web pages have no button: the stage can't show them.

A sound file (`.mp3`, `.wav`, `.ogg`, `.flac`, `.m4a`…) is shown like
anything else: lined up, taken, a step in a plan, played and paused and
jumped in from its timeline, and the plan moves on when it ends. It has no
picture, so what was on stage stays there while it plays: slides, a
passage, a picture or pages. A video doesn't stay under a sound, since it
would go on playing. Whatever goes on stage next takes the sound's place,
and clearing the stage stops it.

Slides go on turning under a sound: Next and Prev step the deck, PDF or
passage it plays over, and the plan moves on only after the last slide.

**A step can bring its own sound.** In a plan, select a step that shows
slides, a passage, a picture or pages; find the sound in search and pick
it; then click the note on the step's row. A number beside it is the slide
the sound starts at: `1` plays it with the whole step, `8` brings it in at
the eighth slide. From there it plays over the step's slides as they turn.
It stops when you go back before that slide, and when the plan moves on.
Click the note again to take the sound off. A sound you put on yourself
over the step is left alone.

```sh
cargo run --release -p lantern-app
```

There are two windows: the **dashboard** for the operator and the
fullscreen **stage** for the audience. Lantern starts with the dashboard
alone. The stage opens when it has a screen and something can reach it (see
*Putting the stage on the projector*); the screen button in the strip (F7)
opens or closes it by hand, which holds until the mode or the screens
change. Once open, the stage stays open when a show ends or you go to
Plan: the projector shows the empty stage, never your desktop, until you
close it (F7 or the button) or quit Lantern. The mouse pointer is never
drawn on the stage. Closing the stage never closes Lantern: in Show its
button turns red and the live picture says the stage is closed.
Closing the dashboard quits; while the projector is in use (a show of a
plan, anything on it, or the stage up in front of the room, see *While it
shows*) it has to be closed twice within a few seconds. In Show the
dashboard is one card.
Across the top, a **strip**: the plan's name (with no plan, **Unsaved show
· Ctrl+O**, which lists your plans to play one), the mode switch and
**End the show**, the running section's time and how the service stands
against its schedule, the time of day, then what isn't ready, the stage's
window, Blackout and Settings. Each says how something stands and opens
what changes it. Under it, the **spine**: the plan as a road, or with no
plan what has been shown so far. What is on the projector is the amber
card on it, with its pages or slides to click (the one on stage marked ●
live, the one the next press shows ○ next). Under that card come what is
lined up, the search, the way back to the plan after a detour, and
**○ Next press**, which says in words what PgDn or Space will do. What is
on stays at the same height on the spine as the show goes on; scroll
away and **Back to now** (Home) brings it back. A plan's standby things
are a bar at the spine's foot. On the right, the **side**: the show's
clock, **On the projector** (what the audience sees, ringed in amber, and
**Clear the stage**), and **Preview**, what the next press or Enter puts
on. Drag the gap between the spine and the side to make the side narrower
or wider; a double
click lets them size themselves again. The widths are kept.

While planning, the plan is in the middle instead, the one brighter
surface on the window's background: the **library** to its left (Lantern's
own sources, then your folders) and the **preview** to its right (what is
picked, its slides, where it is from and how it plays, and Look & timing).
The strip floats over all three with the plan's name and its settings, and
**Play the plan**.

There is one screen, the same before and during the service. The plan is
edited where it is: the selected step's row carries small buttons to rename
it, move it and remove it, F2 turns its name into
a field, and a click on its length, or a section's time, turns that into
one; Enter or Esc is done. Ctrl+Enter adds the result you're looking at right
after it, where the pink line shows while you search.
**Add step** at the end of the plan adds a **Section**, **Live slot**,
**Black** or **Note**. The **‹** beside the plan's name (Ctrl+O) goes to
your plans: the one that's open, your templates, **New plan** and the
saved ones. A new plan starts on its name, and with no plan to reopen
Lantern starts on that list. The plan saves itself as you edit it.

Results show a thumbnail: a picture, a PDF's or a deck's first page or a
video's still
(YouTube too). The library's are made in the background once it is
indexed and kept in the data folder, so the next start shows them at once.

While planning, a sound file, or a video, looked at in the preview has
**Listen**: you hear it on this computer, apart from the projector, and
pressed again it stops. It stops by itself when Show is entered, or the
stage plays a sound. A passage has a book instead, and its result says how it
starts. While planning, a plan step's row has the time of day it comes
(once the plan has a start time), its dot on the rail, a small picture
with its length or page count in the corner and how far its download has
come while it has one, its name over a line of where it's from and what
it is (or what's wrong with it, amber when it may sort itself out and red
when it won't), and its length beside a mark for whether it goes on by
itself or waits. In a service a plan step is one line: its dot on the
rail, its name, and at its end the one thing worth saying of it: what's
wrong with it, how far the stage is into it, what kind it is, or how long
it takes. Selecting it opens a second line with what can be done to it.

The rail down the left of the steps shows how the plan moves. A filled dot
with a line on to the next step goes on by itself; a hollow dot waits for
you. Click a dot, or the line under it, to join it to the next step or
part them. In a
service, grey is past, the stage's colour is on the projector now (its
line fills as it plays), and a ring in that colour is next. Beside the steps of a
section that repeats, a dotted line curls back from its last step to its
first.

While planning, the rail is worked by hand, and every line on it says
what it is set to, in a gap at its middle.

Press a step's dot and pull to another step. Which line is drawn follows
the way the pull goes, and changes with it as it goes:

- **To the left** of the dots: a loop round the steps from the one to the
  other, whichever way the pull runs. Those steps come twice, until you
  say otherwise. Its line is on the left and says how often (`×2`, `∞`,
  `10:30`).
- **To the right**: over three steps or more, they come in an order drawn
  afresh each time. Its line wanders, on the right of the dots, with the
  crossed arrows at its middle.
- **Straight along the dots**: up, a loop; down, every step between goes
  on by itself into the next, the line down the dots.

What letting go would do shows as it is pulled, with a mark beside the
pointer. A line's mark sits at the middle of the whole line: on the step
there, or between the two either side of it.

A loop or a drawn order round some steps has no name and no heading; it is
its line. Round all a section holds, it is the section that is set. One
group can be both, and a loop can go round a drawn order. Neither crosses
a section's heading: pulled there it turns red and nothing happens, as
does a drawn order over fewer than three. They follow their steps: moved
or removed, the last step hands the end to the one before. A loop or a
join left round one step is gone, as is a group left with nothing to
say, and a section dragged so that one would be left round one step
turns red.

A section has a dot of its own, on the rail by its name: a click folds it
away or opens it, as does the arrow beside its name. A double click on its
heading, or F2, renames it right there, as a step is renamed in its row; a
new section starts that way, so what you type next is its name.

**Right click** opens a ring that holds only what is that thing's own.
On a section's dot or anywhere on its heading: every step goes straight
on, all of it comes again, all of it in a drawn order; the whole plan's
are under Plays in its settings. On a step's dot: go straight on, come
again. On the line between two steps: go straight on, or wait here. On a
loop's line: how often it comes. On a drawn order's line: one button,
lit, that takes the order away. Beside a section's name are marks for
what is on; they are not buttons. Esc or a click elsewhere closes the
ring.

How often is: **− ×2 +** for a number of times (fewer than twice is
once: the loop is gone), **∞** until you move on, and a clock with a box to type
a time of day in (`10:30`), which holds as soon as it reads as one. With
a time, its pill grows into a small card that holds what is the time's
own: how it ends when the time comes, and what that comes to:

- ■ **there and then**: what is on is cut off, and the plan goes on.
- ⏭ **with the step**: the step that is on is finished, and the rest of
  the round is left out.
- ↺ **with the round**: once round is finished first. This is the usual.

`×4 → 10:33 +3:28` reads: four times round, ending at 10:33, three
minutes twenty-eight past the time. Cut off, it says how far into the
step (`■ 1:47`). It is worked out from the plan's start time and what
comes before; a plan with no start time can only say how long once round
takes (`↻ 8:22 ?`). A section that comes again until a time says so
beside its name, with the minutes it runs past (`↻ 10:30 +1`).

In a service the row over the plan shows how long it has run, the time
it is held against, how far it runs late (↑) or early (↓), and when it is
now expected to end; its bar is grey where a section is over and the
stage's colour where the service is. A section that is over folds to one
grey line with a tick and how long it took. The section the service is in
has the stage's colour, and one that repeats a number of times says which
round it is on (`2 / 3`). A section still to come says when it is due,
with a start time, and how long it has. **Up next** wears the rail's ring
and counts down when the step on now goes on by itself.

Over the plan, large, is how long it takes: sections count for their
time, steps outside one for their length, and what repeats a number of
times counts that often (a `+` after it means something repeats with no
number to it). ◎ beside it sets a target for the whole service, and then
↑ or ↓ says how far over or under the plan is. ▪ is what the steps
themselves add up to, when the sections' times make the plan longer. With
a start time the row says when the service ends. The bar under it has a
part for each section, as wide as its time and as full as its steps.

The plan itself, on its row at the top, has three small buttons for how
it moves: its steps go straight on or wait, it comes again or once, and
its steps come in a drawn order. A step has the repeat button among its
actions. Space follows a repeat, innermost first.

Ctrl+K opens the search (in Show it is a row on the spine, and typing
opens it), and while it's open typing goes to its box, so every shortcut
is a key that doesn't type. Esc empties the box, and closes the search
once it's empty. Find files and Bible verses, type a reference like
`jn 3 16-17`, or paste a YouTube link. The preview under the live picture
shows what you're looking at (a result, or a step you clicked), and
otherwise what the next press puts on: Enter does the first, PgDn the
second. A single click
on a result or step only lines it up; a double click shows it at once.

| Key | Does |
| --- | --- |
| Enter | look at the top result, in Show press again to show it (with no plan, or in a plan's live slot, it shows at once); with the box empty, show the selected step |
| Tab | complete a half-typed bang |
| ↑ ↓ | pick a result (previews it) |
| ↑ ↓ with no search | move through the plan's steps, or your plans in the list; Enter shows the step or opens the plan |
| PgDn, PgUp | next / back: slide, page, or plan step (what clickers send) |
| Space | next, while the search is closed (open, it types) |
| click a page or slide on the spine's amber card | jump to that verse, stanza, page or slide; while black, lift the black onto it |
| → ← | the same, while the search box is empty, or once something's on stage until you type again |
| → ← while planning | a tree's keys: → opens a section or folder, then steps into it; ← closes it, and from inside goes up to its heading |
| Home, End | with no search, the first / last step, plan or library row; in a show of a plan, Home brings the spine back to what is on |
| F6 | while planning, give the arrows to the library beside the plan, or back |
| Ctrl+Enter | add the result you're looking at after the selected step |
| Alt+Enter | keep it on standby instead: ready under the plan, not in its order |
| Ctrl+Space, play key | play / pause |
| Ctrl+B | blackout; PgDn or PgUp lifts it again, onto the same picture |
| Ctrl+Shift+B | clear the stage: take what's on it off the projector |
| Ctrl+K | open the search |
| Esc | clear the search box, keeping its bang chip for the next search; again closes the search |
| Del | with no search, remove the selected step |
| F2 | rename the selected step, in its row, or the selected section, on its heading; with nothing selected, the plan, in its settings |
| Backspace | in an empty box, take the bang chip away |
| Alt+↑ ↓ | move the selected step (or drag it: the list opens a gap where it'll land; a section brings its steps; Esc lets go) |
| Alt+→ ← | put the selected section inside the one before it, or move it out a level (three levels deep); dragging a section left or right does the same |
| Ctrl+Z | take back the last edit of the plan (a removed step comes back); in Show, unless the plan is unlocked, put back what was on before the last thing shown (the button says what). It does nothing while you type a search: in the search box until you empty it, show something with Enter, **Show now** or a double click (the next letter then starts a new search), or play the plan, and in the library's find box until you leave the box or empty it. The search a live slot opens with isn't your typing: Ctrl+Z works there until you type in the box |
| Ctrl+Shift+Z | do again what Ctrl+Z took back, until the plan is edited anew; like Ctrl+Z, not while you type a search |
| Ctrl+S, Ctrl+O | save the plan, list your plans (Esc goes back); in a show with no plan, Ctrl+S keeps it as a plan |
| Ctrl+N | in the list of plans, a new plan; in a plan, **Add step**: ↑ ↓ choose the kind, Enter adds it |
| Ctrl+E | in a show of a plan, unlock the plan for a change; again locks it |
| Ctrl+1, Ctrl+2 | Plan mode (in a show of a plan, pressed twice, ends it), Show mode |
| F7 | open or close the stage window (up in front of the room, pressed twice to close) |
| Ctrl+, | settings: folders, Bibles, image search key, colours |

### Changing keys

Every key in the table can be another: under **Keys** in Settings, click a
key and press the new one (Esc gives up, ↺ puts the usual key back). A
letter needs Ctrl or Alt, or it would type. In the config a key is written
like `ctrl+t`, `alt+up`, `f9` or `pagedown`. Buttons and hints show
the keys you chose. While you type a search, the keys a text box edits
with (Ctrl+Z, Ctrl+Shift+Z, Ctrl+A, C, X and V) are the box's whatever
you put on them: what you move onto one waits as Ctrl+Z does, and undo or
redo moved to another key don't wait. Each key that waits says so in
Settings. In `config.toml` it's the `[keys]` table, holding only
what differs from the usual:

```toml
[keys]
new = "ctrl+t"
blackout = "f9"
```

### Plan and Show

Lantern is always in one of two modes, switched at the top or by key:
Ctrl+1 is Plan, Ctrl+2 is Show. Lantern opens in **Show**.

- **Plan**: making and managing plans. Nothing reaches the projector: a
  step or a search result is looked at on this screen only, and Enter adds
  a result to the plan. **Play the plan**, pressed twice so a stray press
  never starts it, shows the plan open in Show.
- **Show**: in front of people. A show always runs, of a plan or of none.
  - **With no plan** (as Lantern opens), what is looked up is shown at once
    on Enter; PgDn and PgUp turn its slides, and the pane lists what was
    shown this show. Each thing shown is a step of an unnamed plan the
    show grows; **Keep it as a plan** (Ctrl+S) keeps it among your plans,
    and the show goes on (kept again, the same plan is written over).
  - **With a plan**, it starts waiting at its first step: it is lined up as
    Up next, and nothing is on the projector, and nothing plays, until you
    press **Begin** (Next). The plan is locked: its steps can't be renamed,
    moved, removed or added to, and no other plan can be opened. Search
    still shows things on the fly. **Unlock to edit** (Ctrl+E) lets what is
    still ahead be changed, for the hymn that is swapped at the last minute;
    what the show has reached or passed stays as it was, the projector is
    untouched meanwhile, and the plan locks again when the show moves to its
    next step. Plan is reached by ending the show: Ctrl+1 pressed twice.

  The search box says what Enter does there: **Enter shows it** where it
  goes straight on (no plan, or the plan's step is a live slot for
  searching), **Enter lines it up** in a plan, where it goes in the preview
  and a second Enter (**Enter again shows it**) puts it on. A result lined
  up waits: PgDn and Space still follow the plan.

  **End the show**, pressed twice, empties the projector and starts a show
  with no plan; the stage window stays open and empty until you close it.
  If the show's plan was changed during it, it asks whether to keep the
  changes in the plan's file (**Keep the changes** or **Let them go**); a
  show with no plan asks whether to keep what it grew as a plan (quitting
  Lantern lets go whatever it grew since you last pressed **Keep it as a
  plan**). The
  answer is kept with the show, so a show not answered yet goes on being
  asked about, through a restart too: in Plan, each one is listed at the
  top of the pane ("Changes to “Sunday” from the show of Sun 7 Dec at
  10:30") with **Keep** and **Let go**. If you plan on in that plan before
  answering, or its file is moved or deleted, **Keep** never writes over
  it: it says so, and the show waits for you to let its changes go. A new
  name given to the plan in the meantime stays.

While planning, the plan pane is an outline: the plan's sections and their
steps (‹ in the strip goes back to the list of plans). A section is one
line: its name, a bar for how full its time is, the same in numbers
(`9/15`), how it moves, and ▶ to rehearse it. Under the pointer or
selected it shows an arrow to fold it away. A selected row stays one
line; what can be done to it comes up at its end while the pointer is on
it. A section can
sit inside another, three levels deep (Alt+→ and Alt+←, or the arrows on
its row): it then folds, moves and counts its time with the one that
holds it. Dragging does it too: up and down say where a section goes,
left and right how far in. The gap moves in and out with the pointer, the
marks under it show the levels it could take there with the one it has
filled, and the section it would be a part of lights up with a line down
its side. A step has no such choice: it is in whatever section it is
dropped under, and that one lights up. A step shows
what is inside it: the videos, sounds and pictures on a deck's slides, by
slide, and the sound that plays with the step.

Beside the preview is a panel with three lenses, picked at its top. **+**
is the library. The sliders are the **look** of what is selected in the
plan (the plan itself, with nothing selected): background, text colour,
font, sizes, how far a picture is dimmed, the reference line, a lower
third's band colour (empty follows the theme). Each value
says where it comes from (all plans, the plan, a section around it) and
typing one sets it here; **set here ✕** gives it back to the level above.
A section's look holds for everything in it. The tick is the **check**:
what isn't ready (a click goes to the step), each section against its
time, and where sound and the stage go.

▶ on the plan's row, or on a selected section, **rehearses** it: its
steps come up in the preview one after another as the service would take
them, and nothing goes on the projector. A step that goes on stays for
its length; one that waits stays until Space or the lit button moves it
on. Under the preview are pause, on to the next, how far the step is, the
speed its clock runs at (1×, 4×, 16×) and stop, and what comes next. At
the end it says how long it took. A video is a still for its length.

**Filling a section.** Select a section and press the fill button on
its second line. The side panel becomes the fill's: a time to fill (what
is left of the section's time) and a number of things, each with its own
switch, so either or both can be asked; the kinds of file to take; the
folder to take them from; the order (as the library holds them, drawn at
random, or what you usually use, leaving out what was on in the last two
weeks); and how the total may stand to the time (≤, =, ≥, ±) with a
margin. What it proposes shows under the section as rows that are not
steps yet, each with how often it has been used, how long since, and its
length. ● keeps one through a new draw, ✕ leaves one out, the crossed
arrows draw again, and the tick adds them to the section. Pictures, which
have no length, share what is left of the time. What you usually use is
what you picked yourself and put on the projector in Show: looked up in
a search, or taken from the library. A step the fill
put in the plan doesn't count when it is shown, so filling with whatever
fits teaches it nothing; replace such a step with something you picked
and it counts again. Files are measured in the background once the
library is indexed, ahead of being asked about, and again when one
changes; the ring with a number says how many are still to be measured.
Until then a file's length is a guess, written with a `~`.

The **library** is the media folders as a tree: a click looks at a file on this
screen, a double click or Enter adds it to the plan after the selected
step, and it can be dragged to where it should go. F6 gives it the arrows
(its heading lights up): ↑ ↓ walk its rows, → ← open and close folders,
Enter adds the file. Folders nest as on disk,
and the filter at the top narrows the tree to what you type. Three small
icons on the folders' heading lay out the open folder as a list, as a
grid of even tiles, or as tiles at each picture's own shape; each folder
keeps its layout, also after a restart. With a step
selected and something else picked, **Replace** puts the pick in the step's
place. The lines inside a step go to their slide: on the projector in a
run, in the preview while planning.

Lantern keeps each service as it goes, in `~/.local/share/lantern/shows`.
If it is closed or crashes mid-show, it comes back in that show
with the plan waiting where it was, and nothing on the projector until
**Pick up there** (PgDn) puts back what was on: the same slide or page, a
video or song paused where it was (within a few seconds, for one left
playing). The service's clock goes on from when
it started. Ending the service, even one picked up this way, ends it for
good. A loop that was going round starts its rounds again.

The limits hold for keys, scripts and the phone remote alike. The phone
works in Show; it does nothing while planning.

### Running a plan

The plan moves when you move it: PgDn (or a clicker) goes to the next
slide, then the next step. Sections are headings; their times only report.
A video starts playing as it goes on stage, and Ctrl+Space pauses it.

While the projector is black (Ctrl+B), PgDn or PgUp only lifts the black,
onto the same slide: nothing moves on behind it, and a video that ends
behind the black doesn't take the plan on. Clicking a verse or page chip
lifts it onto that one.

Something shown on the fly in the middle of the plan is a detour. **Back
to the plan** returns to exactly where the plan was left: the same step,
the same slide or page, and a video or song paused at the point it had
reached, for you to play on. A detour from a detour still goes back to the
plan. The next press (PgDn, Space, a clicker) says **Back to the plan** and
does it, once the detour has no slide left to turn. If the projector had been cleared before the detour, it comes back
clear.

Edits while the service runs (**Unlock to edit**) change this service's
copy of the plan only: the plan's file stays as it was prepared. Steps can
be added, removed, moved, renamed and changed; joining steps to go on by
themselves, loops and drawn orders, the look, a new note, standby, folders and Bibles
wait until the service ends ("that can't change while the service runs"). With the
plan locked, Ctrl+Z (or **Undo take**, which names what it puts back) puts
back what was on before the last thing shown,
held as it was (page 1 of Sermon Notes, say); pressed again, it puts the other
back. Once the projector is emptied, by Ctrl+Z or anything else, there is
nothing to put back until something is shown again.

A step can go on by itself: click under its dot on the rail to join it to the next. A
video then moves the plan when it ends; an image, PDF, passage or black
screen after its length (shared among its pages or slides), and its row
counts down. Sections, live slots and notes always wait for you.

### Bangs

Start the search with a bang to ask only one kind of source, like Brave's
search bangs. An empty box lists them; Tab or Enter completes one. Once
typed with a space after it, the bang turns into a chip beside the box,
which keeps only what you're looking for; Backspace in the empty box takes
the chip away again.

| Bang | Searches |
| --- | --- |
| `!b` | the Bibles: verse text, or a reference like `!b jn 3 16` |
| `!f` | the media folders |
| `!h`, … | one folder, by the bang you gave it in Settings |
| `!yt` | YouTube, with a YouTube Data API key or yt-dlp (Settings → YouTube); with neither, "Pick on YouTube" opens YouTube's own search in a lantern window, where a click adds a video |
| `!gi` | images on the web, through the [Brave Search API](https://brave.com/search/api/) (needs a key) |

`!yt` and `!gi` go over the network and take a few seconds, so they search
when you press Enter instead of as you type, and a plain search never asks
them. A YouTube result previews and downloads like a pasted link. An image
is downloaded into `~/.cache/lantern/images`, so pasted image links work
too. Image search uses SafeSearch strict.

A file that is in none of your media folders, like something you just
downloaded, doesn't have to be moved into one. Paste or type its path in
the search (`~/Downloads/video.mp4`), or copy the file in your file
manager and paste that, and it is a result like any other. A plan that
shows such a file depends on it staying where it is, so the step offers
**keep a copy**: the file is copied to where Lantern keeps plans' media,
and the step shows the copy from then on.

Give a folder its own bang in Settings (the field after its path) or with
`bang = "h"` in `config.toml`, and `!h himno` searches only that folder;
folders may share a bang. `!f` still searches every folder. A bang Lantern
already uses (`b`, `f`, `gi`, `t`, `x`, `yt`) can't be taken.

A folder whose files are named by number or code (`004.mp4`) can have a
**names file**: a text file with a line for each file, its name, a tab and
its title.

```text
004<tab>Himno 4 · Alabanzas sin cesar
005.mp4<tab>Himno 5 · A ti, glorioso Dios
```

Point the folder at it in Settings (**Names file**, under its path) or with
`names = "~/himnos.tsv"`, and each file is shown and found by its title. A
file's extension can be left out, a file in a sub-folder is named by its
path from the folder (`coros/005.mp4`), lines starting with `#` are
skipped, and a file the list leaves out keeps its own name. The list is
read when the folder is indexed: after editing it, save Settings or start
Lantern again.

A number finds the file numbered so whatever zeros it is written with:
`4` finds `004` first, then `040`, `041`, `400`.

Every source declares its own bangs (`Source::bangs`), so a new source
brings its own.

The strip has a button for each bang, so nobody has to remember them: a
book for the Bible, a play mark for YouTube, a folder, a picture, a clock,
a pencil for your own text. A folder's own bang shows as it's typed
(`!h`). A button only opens the search on its bang, exactly as typing it
would, and its tooltip says which bang that is. They show in a window
1100 wide or more.

The plan's YouTube videos (its steps and its standby shelf) download ahead
of time (720p H.264) into `~/.cache/lantern/youtube` as soon as they enter
the plan, and the dashboard shows each one's download state. They usually
finish long before they're needed, so the service doesn't depend on the
network.

A video shown outside the plan, searched and thrown on screen, plays
straight from YouTube and leaves nothing on disk. It starts a few seconds
after you look at it, can be paused, scrubbed and replayed like any other,
and needs the network for as long as it plays. If it can't be streamed it's
downloaded instead, and adding it to the plan downloads it. Lantern plays
one fixed video stream and one audio stream side by side; the adaptive
stream it tried before changed quality as it went, which froze the picture
and dropped the sound. Settings → Library → **YouTube** switches this off
(`always_download = true`), and then every video is downloaded first.

The open plan's pictures and PDF pages are loaded when it opens and kept
while it's open, the standby shelf first, so any of them shows at once in
any order; an image at a link is downloaded then too. They're let go when
they leave the plan or another plan opens. Decoded pictures are kept up to
512 MB (about sixty at full HD); past that, the rest load when they're
next, as videos always do: a video's player is only made for the one
lined up and the next step's. Within those 512 MB, a PDF or presentation
on the projector has the pages either side of the one shown made ready,
and one coming up next its first page, so a page turn never shows black:
until the page turned to is ready, the one before stays up.

The cache is plain `.mp4` files, safe to delete. A video unused for 30 days
(not played, previewed or in the open plan) is deleted when Lantern starts.

### Plans

The plan pane holds the rundown you build with Ctrl+Enter. Click its name to
rename it. The plan saves itself a moment after each change, before
another plan takes its place, and when Lantern closes, to
`~/.local/share/lantern/plans/<name>.json` (or under `$XDG_DATA_HOME`). A
new plan gets its file once it has a name or a step, one started from a
template once you change it, and never replaces another one with the
same name (`sunday-service-2.json`). One saved before you named it is
`untitled.json` until you do, and then takes the name; a file named any
other way keeps its name. A name you're still typing is kept
when Lantern closes. Undo (Ctrl+Z)
takes back an edit whether or not it was saved. Ctrl+S saves at once and
says so. **Open** (Ctrl+O) lists the saved plans, newest first. **New**
(Ctrl+N) starts an empty one. If a change can't be written (a full disk,
a folder you can't write to), the reason shows under the plan's name and
**Save** shows in the strip to try again; leaving that plan asks whether to
**Try again**, **Discard** the changes, or **Keep editing**. The same
happens when the plan's file was changed, moved or deleted by something
else since Lantern opened or saved it (edited by hand, or by Lantern on
another computer sharing the folder): Lantern never writes over it by
itself, and Save or Try again replaces it with your plan. The app
reopens the last plan you opened or saved, and says why if it can't.

**Undo.** Every edit of the plan can be taken back: its name, start and
target times, whether it's a template, a step's name, sound or length, a
removal, a move. The ↶ and ↷ beside the plan's name undo and redo (Ctrl+Z,
Ctrl+Shift+Z), and their hints say what they would take back ("Undo: Remove
step"). A step taken off with its ✕ leaves "Removed “Prayer”" with an
**Undo** button until the next edit. Typing in one field undoes as one edit;
the last 50 edits are kept, and opening another plan starts afresh.

**Templates.** The ☆ beside a saved plan makes it a template, such as
"Domingo" with its sections, times, live slots and notes. Templates sit at
the top of the list; clicking one starts a new plan from it, titled
with today's date ("Domingo 2026-11-15"), with everything but what its live
slots showed last time. **Edit** opens the template itself.

Before the service starts, Ctrl+Enter adds to the end of the plan; once it has
started, right after the current step.

**Standby.** Some things you want ready without knowing when, or whether,
they'll be needed: a spare song, a notice to move a car. Alt+Enter puts
the result you're looking at (or, with no search, what's lined up, such as
the selected step's) on the plan's standby shelf, under its steps. A click
there lines it up and a second click or Enter shows it; ↓ past the last
step reaches the shelf too. Showing from standby doesn't move the plan:
PgDn goes on from where it was. ✕, or Del while it's lined up, takes it
off. The shelf is saved with the plan and comes along with a template.

**Your own text.** `!x Bienvenidos` shows what you typed. ` | ` starts a
new line and ` || ` a new slide, since the search box has one line:
`!x Feliz sábado | a todos || Dios les bendiga` is two slides. Like
anything else it can be shown, added to the plan or kept on standby.

**The verse in the corner.** While a Bible passage is on stage, its lower
right corner says where it is and in which Bible ("Juan 3:17 · RVG"),
following the verse as you step through. It sits in the margin the text
leaves free. Settings → Default look → **Verse** hides it (`no_reference = true`
under `[stage]`), for all plans or for one with a look of its own.

**Time on stage.** `!t` finds what shows time: **Clock** (the time of
day), **Timer** (counts up from when it's shown) and countdowns. `!t 7` is a
seven-minute countdown, `!t 2:30` one of two and a half minutes, and also
one to half past two. A plain search for "clock", "timer" or "countdown 7"
finds them too. They're shown, added to the plan or kept on standby like
anything else; a countdown counts from the moment it goes on stage, stops at
0:00, and in a plan has its length, so a step set to go on by itself moves
on when it runs out. Their figures are set several times larger than a
passage's text, in the stage's font and colours.

**Stage look.** Settings → Default look sets what the audience sees: a background
colour and image (covering the screen, also shown when the stage is clear;
blackout stays black), the text colour, the font (type to find an installed
one), and a size range. Text is set as large as fits between the two sizes,
so a short line is big and a long passage shrinks to fill the screen. Text
that doesn't fit even at the smallest size is split into more slides, at
its lines, then sentences, then words, about even in length; PgDn and the
arrows step through them like verses. A
sample shows the look as you type, and the dashboard's monitors are true
miniatures of the stage. In `config.toml` it's the `[stage]` table:

```toml
[stage]
background = "#1b2a3a"
image = "~/Pictures/cross.jpg"
text = "#fff4d6"
font = "DejaVu Serif"
min_size = 40   # points on a 1080-line screen
max_size = 96
dim = 60        # % the image is dimmed under text; 0 leaves it as it is
band = "#16306b" # a lower third's band; empty follows the theme
```

Where text is set over the image, the image is dimmed toward the background
colour so the words read; an empty stage shows it as it is.

**This plan.** What belongs to one plan is set in the plan, not in
Settings: click the plan's name in the header and its panel opens where the
side panel is. It has the plan's name, when it starts, its target time,
whether it is a template, its own media, its own look, **Make a copy**
(saves the plan as it is now to a file of its own, named “<name> copy”, and opens it; the plan's own file keeps it as it was copied, with a name you were typing), **Export** and **Delete** (press twice;
Ctrl+Z right after brings the plan back). Settings keeps what holds for
this computer and for every plan.

A plan can have a look of its own, for a Santa Cena or a youth night:
under **Its look** each value says **default** while it comes from the look
for all plans; type another and it is **set here**, and the ✕ beside that
goes back to the default. The look is saved in the plan, so opening the
plan anywhere brings it. Opening another plan while something is on stage
leaves that as it looks: the new plan's look starts with the next thing
shown.

**Its media** lists folders of media only that plan needs, such as a
campaign's: **+** adds one, Enter keeps what you typed. They're searched
like your media folders while the plan is open, and no longer once another
plan is. They're saved in the plan, written as you typed them
(`~/Church/Campaña`); one that isn't on this computer is marked in red.

**Starts** is when the service begins, on a 24-hour clock (`10:30`).
With it, each section still to come says when it's due ("10:45 · 12 of 15
min planned"), counting each section before it for its time, or without
one for its steps. The header counts down to the start ("starts 10:30 · in
12 min") and, once the service is under way, says how far it runs from that
schedule ("4 min behind", "2 min ahead", "on time") in place of "ends in".
A section counts for its whole time even when its steps are shorter, so a
late start reads as behind until time is made up.

**Export**, at the foot of the panel, puts the plan and everything it shows into one
file, `Sábado.lantern` in your Documents, to take or send to another
computer: the files its steps and standby shelf show, its own folders
whole, its look's image, and its YouTube videos as downloaded. What can't
be found is left out and named. Exporting again replaces the file. It's a
zip with nothing compressed, so any archive tool opens it. On the other
computer, **Import a plan** at the end of the list of plans shows the
exported plans in Documents, Downloads, the desktop and on anything plugged
in, with a field for one somewhere else. Importing copies the media into
Lantern's own folder (`bundles/` beside `plans/`), so the USB stick can
come out, and opens the plan; if a plan of that name is already saved, the
new one is named apart ("Sábado (imported)"). Deleting an imported plan
removes its media the next time Lantern starts, once no copy of it uses
them.

Under the folders, the Bibles you have: click one and the plan searches
only the ones lit; with none lit it searches them all. A plan that names a Bible this computer doesn't have
searches them all.

**Ready check.** While something in the plan isn't ready, a line under its
name says so ("2 not ready yet", "1 problem"), and each step that isn't says
why: a file that's missing, something the stage can't show, a YouTube
download still going (amber) or failed (red), an image link not downloaded
yet.

**Live slots** are the parts of a service you'll fill on the spot ("the
director's song choice"). Give one a search in its strip (`!yt`, `!b`, or a
whole query like `!b juan 3:16-18`); when the service reaches it, the
search box opens with it, ready for Enter. Its row says how much was shown
in it.

Clicking a step selects it and lines it up to look at; Enter (or **Show
now**, or a double click) puts it on stage and moves the plan there, so
nothing reaches the projector from a stray single click. In a show it
stays lined up while the plan goes on, until the plan reaches it or goes
past it. Esc with the search box empty, a second click on its row, or
something else lined up in its place lets go of it, and the preview shows
what the next press puts on again.

**Sections and time.** Split the plan into parts with a time budget, such as
"Alabanza, 15 min" and "Palabra, 30 min": select a section and click its
numbers (◎ when it has no time yet) and type its time (`15` is fifteen
minutes, `4:30` four and a half). Each section header shows how it's
doing as a bar and numbers: `12/15` minutes planned, turning the stage's
colour when over, and `6:40 / 15:00` while it runs. Once a section starts, its header shows the time
against its budget, and the strip shows how much is left, or how
far over it is, plus when the service should end. It warns, it never stops
you: "on track", "tight" when it should end in the last minute or tenth of
its budget, "over" past it. Each step's length is the one you typed, else
the one its source gives (a YouTube video's), else its real length once
loaded, else a guess shown as `~4 min`. A playing video counts what's left
of it exactly.

### Configuration

**Settings** (Ctrl+, or the gear in the strip) edits the config from the
app, and takes the whole window while open. Its list has two groups.
**This computer**: Screens, Library (media folders, Bibles, the Brave
key), Appearance (the colours file, glass, motion), Keys, Phone and
Service. **Every plan**: the Default look. What belongs to one plan is in
that plan's own panel, not here. **Save**
(Ctrl+S) writes the file and applies it at once: the folders and Bibles are
reindexed and the colours reload, no restart. It rewrites the file, so
comments in it are not kept. Path fields suggest what's on disk as you
type, like a shell: an empty field lists your home folder, `musica` finds
*Música*, and clicking a suggestion or Tab takes it and goes inside.

The media folders are watched: a file added, removed or renamed shows up in
search (and in a search already on screen) about a second later, without
a reindex. A folder that isn't there when Lantern starts, such as an
unplugged drive, isn't watched until the next save or start.

The app reads `~/.config/lantern/config.toml`, or the file named by
`LANTERN_CONFIG`. Relative paths are relative to the config file, and `~`
works. Unknown keys are errors, so typos show up on the dashboard.

```toml
# Settings go before the first [[folders]] or [[bibles]], or TOML reads
# them as part of that table.
brave_api_key = "…"       # optional, for !gi image search
colors = "~/.config/amane/colors.json"  # optional, see below
stage_output = "Epson EB-X41"  # optional: the screen the stage prefers, see below
on_service_start = "dunstctl set-paused true"   # optional, see While it shows: as showing starts
on_service_end = "dunstctl set-paused false"      # and as it ends

[[folders]]
path = "~/Videos"
label = "Videos"          # optional
bang = "v"                # optional: !v searches only this folder
names = "~/videos.tsv"    # optional: titles for its files, see Search

[[folders]]
path = "/media/church/Music"

[[bibles]]
lang = "es"               # "es" or "en": which reference names to accept
path = "~/bibles/rv1909.json"
name = "RV1909"           # optional
```

`!gi` needs a Brave Search API key: sign up at
[brave.com/search/api](https://brave.com/search/api/), which includes free
monthly credit, and paste the key into the config. Keep the config file
private, since the key is billed to you.

Folders and Bibles are indexed in the background at startup. The dashboard
says so while it indexes, and names any source that failed to load.

The dashboard's colours are Material colour roles (`primary`, `surface`,
`on_surface_variant`…). `colors` names a JSON file of them in the format
[Matugen](https://github.com/InioX/matugen) templates write, so a desktop
themed from its wallpaper can theme Lantern too; the file is read again
whenever it changes. Without it, Lantern uses Material's baseline dark
palette. [docs/DESIGN.md](DESIGN.md) says which role goes where.

Settings → Appearance → **Glass** lets the desktop show through the
dashboard: **See-through** goes from solid to 80%, and follows the slider
as it moves. **Blur** has the desktop blur what shows through, which is
what keeps text readable over a busy wallpaper. How strong the blur is,
and whether there is any, is the desktop's to say: Lantern can only draw
its own window. On Hyprland the switch works at once; on other desktops
that blur behind windows it takes effect when Lantern next starts. The
stage window is always solid. In the config they're `see_through = 40`
and `no_blur = true`.

The dashboard moves a little to say that something happened: the step
that goes on the projector rings once, and when the phone put it there
the stage says so for two seconds. A refusal shakes the mode's note, a
new step flashes where it landed, the mode switch's pill slides, and a
section's steps close under its heading. Nothing loops. **Motion** in Settings
turns the moving off (`no_motion = true`); what the phone did is still
said.

### Putting the stage on the projector

Where the stage goes depends on the screens connected:

1. **The preferred screen, whenever it is connected.** Settings →
   **Screens** shows each screen with what is on it (the stage, the
   dashboard) and, under them, **The stage prefers**; picking a screen
   there and saving keeps it as `stage_output`, by its make and model, so it
   is the same screen on any plug. While it is connected the stage is open
   on it, from the moment it is plugged in and in every mode, showing its
   background until something is shown.
2. **Otherwise, where you last moved it.** In Show the
   stage opens on a screen the dashboard isn't on. Move it to another, and
   Lantern remembers that for the same set of screens (in `screens`, beside
   the saved plans).
3. **With one screen, nowhere.** There is no stage window: the dashboard's
   live picture is the stage, and a video plays in it.

If the stage's screen is unplugged mid-service the stage closes and the
live picture says the projector is gone; plugged back, the stage returns.
F7 still opens or closes the window by hand, until the mode or the screens
change. A stage that is open stays open, empty, as a show ends or
Plan is entered; with other screens plugged in by then, it goes where they
say.

This needs Hyprland for now: iced can't list monitors or fullscreen on a
chosen one, and on Wayland only the compositor places windows, so Lantern
asks Hyprland (`hyprctl`). Elsewhere, move the window yourself: the stage's
app id is `lantern-stage`, the dashboard's `lantern-dashboard`.

### Before it starts

**Play the plan** looks round first, and says what it finds over the
plan, with **Start anyway** and **Not yet**: a step that won't show or
isn't downloaded, the sound muted or at 0, and sound going to a different
output than as the last service started with the same screens connected
(the speakers at home and the projector's sound at church are both
remembered; which screens are connected is known on Hyprland, and
elsewhere one output is remembered for all). It never refuses, and with
nothing to say the service just starts. Sound is asked of PipeWire
(`wpctl`), and only for a plan that plays any; without `wpctl` nothing is
said about it.

### While it shows

The stage is **up in front of the room** while its window is open in
Show, and after a show that played a plan in it or put something on it,
until you close it (F7 or the button) or quit, even if its screen drops
out and comes back: the empty stage after a service counts, in Show or
in Plan. A stage open while you plan that no show has used, as the
preferred screen opens it, doesn't: nobody is watching it. Closing a
stage that is up is asked twice: the first press of F7 or the button
only arms it (the button says **Again to close**), so one stray press
can't drop the projector to the desktop.

With a show of a plan running, anything on the projector, or the stage
up in front of the room, Lantern asks the desktop not to turn the screens
off: a still slide through a sermon, or the empty stage after it, is not
idleness, and a screen locker would draw over the stage. It asks
`org.freedesktop.ScreenSaver` on the session bus, which hypridle, KDE and
GNOME answer. While you plan nothing is asked, unless the stage is still
up from a show, and it ends when Lantern does. Settings → Screens →
**Keep the screens on** switches this off (`no_keep_awake = true`).

For the length of a show of a plan, and while the stage is up in front of
the room, it also asks the notification service to hold its popups, with
the `Inhibit` that KDE added to `org.freedesktop.Notifications`: a popup
over a fullscreen window is in front of everyone. Most other notification
daemons have no such call. For those, name a command to run as showing
starts and one as it ends (once no show of a plan runs and the stage is
no longer up in front of the room, or as Lantern closes before then),
under Settings → **Service** or in the config:

```toml
on_service_start = "dunstctl set-paused true"
on_service_end = "dunstctl set-paused false"
```

They run in `sh`, one at a time in the order they were asked for: each
waits for the one before it to end, for up to 5 seconds, so closing and
opening the stage quickly can't leave them out of order. Lantern never
waits for them: as you quit, its windows go at once, and the end command
still runs in its turn, after a start command that hasn't ended yet. If
Lantern is killed mid-service, the end command never runs.

Lantern can't keep a popup off one screen by itself: on Wayland a
notification daemon draws on a layer of its own, and most put it above
fullscreen windows. To keep popups off the projector for good, show them
only on the dashboard's screen: in mako, `output=eDP-1` (your laptop's
screen, as `hyprctl monitors` names it); in dunst, `follow = none` with
`monitor =` that screen's number.

### End-to-end screenshots

`scripts/e2e.sh <script> <outdir>` runs the real app on two headless
outputs, follows a script from `scripts/e2e/`, and saves a screenshot of
both windows at every `shot`. With sway installed, the run gets a headless
sway of its own, and nothing shows on your screen. Without it, or with
`E2E_COMPOSITOR=hyprland`, it uses your Hyprland session.

Keep a run off your desktop: `E2E_COMPOSITOR=sway` makes a missing sway stop
the run instead of using Hyprland, and the script passes your session bus
through, so point the app at one that doesn't exist (otherwise, while the
stage is up, it asks your desktop to stay awake and hold notifications):

```sh
E2E_COMPOSITOR=sway DBUS_SESSION_BUS_ADDRESS=unix:path=$HOME/.cache/no-bus \
    scripts/e2e.sh scripts/e2e/dashboard.script ~/.cache/lantern/e2e/dashboard
```

The commands below leave these out to stay short. The app's own tests
(`cargo test -p lantern-app`) read your Hyprland's outputs: run them with
`HYPRLAND_INSTANCE_SIGNATURE` unset.

> **A Hyprland run changes your screens.** It adds two outputs to your
> session and removes them at the end, and other apps see that: Steam's
> window has crashed and reopened during runs. The stage window can also
> show on your own screen for a moment before it moves to its headless
> output. `basic`, `media`, `library`,
`dashboard`, `launcher`, `plans`, `timer`, `settings` (run it with
`LANTERN_CONFIG` pointing at a copy: it saves), `youtube-official`,
`youtube` and `online` (these need the network) cover hymns, images,
video, PDFs, Bible passages, the dashboard, bangs, plan files, YouTube's
player, YouTube downloads and search, and image links. `youtube` and
`youtube-thumbs` go through yt-dlp, so run them with
`LANTERN_CONFIG=scripts/e2e/yt-dlp.toml`. `youtube-key` shows the key
setup, and `youtube-pick` picking on YouTube's site; its header says which configs show which answer. The YouTube scripts
play sound;
to keep them quiet, play it into a null sink:

```sh
module=$(pactl load-module module-null-sink sink_name=e2e_quiet)
PULSE_SINK=e2e_quiet scripts/e2e.sh scripts/e2e/youtube-official.script ~/.cache/lantern/e2e/yt
pactl unload-module "$module"
```

A shot while planning has no stage picture: the stage window is closed
then, and `windows.log` says so.

```sh
scripts/e2e.sh scripts/e2e/dashboard.script ~/.cache/lantern/e2e/dashboard
```

Each run gives the app a fresh home, `<outdir>/home`, so an export or a
download never lands in yours, and saves plans in a fresh `<outdir>/data`. `reopen`
checks that the next start reopens the plan `plans` saved, so it shares its
data folder:

```sh
scripts/e2e.sh scripts/e2e/plans.script ~/.cache/lantern/e2e/plans
E2E_DATA=~/.cache/lantern/e2e/plans/data \
    scripts/e2e.sh scripts/e2e/reopen.script ~/.cache/lantern/e2e/reopen
```


## Phone remote

Lantern serves a small web page that runs the show from a phone: step
through slides, take or clear the stage, search and show a result. Turn it
on and find its address in **Settings → Phone**, which shows a QR code. The
phone needs no app, only a browser.

- **Same network (LAN).** The server listens on every IPv4 address of the
  computer, on a fixed port so the address on a phone's home screen keeps
  working. Scan the QR code, or type the address shown in Settings. The
  phone and the computer must be on the same Wi-Fi or wired network.
- **Over Tailscale.** Install [Tailscale](https://tailscale.com/) on the
  computer and the phone, sign both into the same tailnet, and open the
  computer's Tailscale address (its `100.x.y.z` IPv4 or its IPv6 address)
  with the same port and token. The server also listens on every IPv6
  address, so a phone given an IPv6 address by Tailscale connects too. No
  router setting or port forward is needed.
- **The token.** The page itself is open to anyone who can reach the port,
  but what it shows and what it can do need the token, which is part of the
  address in the QR code. Share that address only with people you trust.

The phone does what a key does in Show. While planning it refuses stage
actions (it says the phone waits until the show); it can still say hello and search. The design is in the `lantern-remote` crate
docs (`crates/remote/src/lib.rs`).

## Progress

- [x] Core model, in-memory index, federated search
- [x] Plans with live slots, session log
- [x] Stage model (program/preview, frames, playback, blackout)
- [x] Sources: local folders, pasted links, Bible (offline, Spanish/English references),
  YouTube search, image search
- [x] Watch local folders for changes (no manual reindex)
- [x] Configuration file (folders, Bibles)
- [x] Desktop UI (dashboard + stage window): images, video, PDFs, Bible, YouTube
- [x] Launcher dashboard with search bangs (`!b`, `!f`)
- [x] `!yt` YouTube search, `!gi` image search (Brave), image links on stage
- [x] Per-folder bangs (`!h` for a hymns folder)
- [ ] Hymnal source (hymns are a built-in sample today)
- [ ] Web pages on the stage
- [x] Choose the stage's output from the app (Hyprland)
- [ ] Sources: online Bible API
- [ ] Multiple outputs (stage + stage-display/confidence monitor + stream)

## What you show, and the services it comes from

lantern is a tool: what goes on the screen, and the right to show it, is up
to whoever runs it. In particular:

- **Showing something to an audience is a public performance.** Songs,
  lyrics, videos, pictures and Bible translations are usually copyrighted.
  Make sure you have the right to show them, for instance through a
  licence like CCLI for worship songs, or the owner's permission.
- **YouTube** videos play in YouTube's own player, as YouTube's terms
  allow; it shows YouTube's own controls for a moment after a jump or
  while paused, and any ads YouTube plays. `!yt` searches with your own
  YouTube Data API key, under YouTube's API terms: Settings → YouTube
  walks you through making one (free, about 100 searches a day) and
  checks it. Lantern ships no key of its own and never signs you in. In Settings → YouTube
  you can choose [yt-dlp](https://github.com/yt-dlp/yt-dlp) instead,
  which downloads videos ahead and plays them without YouTube's player:
  YouTube's [Terms of Service](https://www.youtube.com/t/terms) don't
  allow that, so it is off unless you choose it, and then it's your
  choice and your agreement with YouTube.
- **Image search** (`!gi`) uses your own key for the
  [Brave Search API](https://brave.com/search/api/) and is bound by
  Brave's terms for it. The images it finds belong to their owners.
- **The Windows download** carries GStreamer and poppler, which are under
  the GNU LGPL and GPL. `THIRD-PARTY-NOTICES.txt` in it says what each is,
  its licence, and where its source is.

This isn't legal advice; the rules differ by country.
