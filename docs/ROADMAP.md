# Roadmap

What's planned next, split by where the work lives: the **core** (the
`lantern-*` crates: resources, plans, the stage model, the engine), which
any front end can use, and the **app** (the Tauri and Svelte 5 dashboard
and stage window). Each item says what it needs from each side. What is
done is in the [changelog](../CHANGELOG.md).

## Root causes

The causes behind many findings at once, from the five-whys passes
([CONTRIBUTING.md](../CONTRIBUTING.md#findings-and-root-causes)), ranked for
fixing. Features come before them, except as
[What comes next](../CONTRIBUTING.md#what-comes-next) says. Each is a `type:root` issue, labelled `scheduled`
once it is listed here, and each release fixes at least one.

The numbers after each root are its two scores on 2026-12-31, on `55a18c0`, as
`scripts/five-whys-check.sh --rank` prints them: first the one for the room and
the operator, which ranks, then the one for developers ("dev"). They are the
first scores counted this way, after #667 and #669 merged and their findings
were added to the roots, all but #677, which waits for five whys and is in no
score. The last five-whys pass was the
[second one of 2026-12-30](https://github.com/AlenEngineer/lantern/pull/681#issuecomment-8243412889).
Ties are broken as [CONTRIBUTING.md](../CONTRIBUTING.md#findings-and-root-causes) says.

1. #483: A renderer owes no page count or first picture by any deadline, so Next can wait for good on a PDF (29, dev 1)
2. #481: A fact several screens need has no query, so each reader works it out its own way (25, dev 8)
3. #678: The Tauri rewrite dropped promised behaviour along with the tests that held it, and nothing compared the two apps (20, dev 2)
4. #567: The stage keeps no state per picture; loading, ready, failed and memory held are read off which map holds a handle (14, dev 0)
5. #578: Work on the UI thread has no budget, so it ships unmeasured (12, dev 1)
6. #585: Where Back lands across a step was never decided (12, dev 0)
7. #569: What a press will do is decided once for its words and again for its act (9, dev 2)
8. #486: The layer that keeps a rule is optional, so most code takes the raw path around it (8, dev 11)
9. #570: Messages to the operator have no owner; each feature keeps its own slot, place and lifetime (8, dev 0)
10. #665: A dashboard snapshot mixes reads from different moments because each engine query locks separately (8, dev 0)
11. #680: The stage window is shown before its page has drawn, because nothing says when it is ready (6, dev 0)
12. #489: The desktop switch is replayed from one process's memory on a 5 s guess, with no session-wide owner (6, dev 0)
13. #484: The show log is the authority, but copies kept beside it are bridged case by case (5, dev 0)
14. #581: When a link a mechanism leans on breaks, it does nothing and says nothing (3, dev 2)
15. #679: Nothing draws the stage's page before the projector does, so words that break or don't fit go unnoticed (3, dev 0)
16. #490: A rule's prose is copied into several docs or tied to code by position, and nothing checks it (2, dev 16)
17. #485: Reading a show log is all or nothing, and errors lose their type and context at each boundary (2, dev 2)
18. #582: The checks a review runs by hand are thrown away after the PR (0, dev 26)
19. #487: The e2e harness acts on timers and checks nothing, so a run that tested nothing still passes (0, dev 13)
20. #568: How code is laid out is review prose with no check, and a should-fix is filed, never fixed (0, dev 12)
21. #575: Nobody owns an isolated run's verdict, its folder's lifetime or where its binary comes from (0, dev 9)
22. #504: A fix brief names the case a review saw, not the rule that must hold, so a fix breaks the next path (0, dev 4)
23. #574: Each script reads a shared format its own way (0, dev 4)
24. #571: What the workflow needs to know is recorded nowhere, so each reader guesses from a proxy (0, dev 4)
25. #576: Repo docs and issues point at things that exist only on the owner's machine (0, dev 4)
26. #493: No test or script enters through the operator's keyboard and widgets (0, dev 2)
27. #572: When a loop, a join or a drawn order ends is decided separately on each path that edits a plan (0, dev 1)

Roots with no scored finding (`cause:process`, or only unscored findings left), after the scored roots:

28. #505: Every PR writes to one spot in CHANGELOG.md, and a local-only union merge hides the conflict until GitHub reports it

## Stage appearance

**Themes with layers.** *(done: background colour and image, font and
colours, for the plan, a section or a slide; a logo, an alert and a clock
over the stage, until Lantern closes)* A stage theme is a stack of layers,
drawn bottom to top: a background (colour, image or looping video), the content, and
optional overlays (a lower third with the reference or song title, a logo).
- Core: a `StageTheme` in the stage model, saved with the plan (a default,
  overridable per step), so a saved plan looks the same anywhere. The stage
  events carry which theme is active.
- App: the stage window renders the layers, and Style edits those it can't
  yet.

## Plan

- **A step's second line** says only its kind ("text"). It should say where
  the step is from and how many slides it has ("himnario · Himno 2 · 4
  slides"). Left over from the Plan mode rebuild.

## Outputs and sources

- **Multiple outputs**: named outputs (main stage, stage display for
  musicians showing the next stanza, livestream overlay) with their own
  program and blackout.
- **Web pages on the stage.**
- **Hymnal source** (hymns are a built-in sample today).
- **Online Bible API** as a source.
- **Cancellation**: pass a cancellation token to `Source::search` so
  superseded searches stop early instead of being ignored.
- **Thumbnails and durations** in the sources, so a result carries both
  before it is shown. Today the app makes a thumbnail when a view asks for it
  (`crates/app/src/media.rs`, kept on disk), and the stage reports a video's
  duration once it has loaded it.

## Development

- **Scripted runs of the app** (`scripts/e2e.sh`): the scripts in
  `scripts/e2e/` drove the app from inside, and the Tauri app has no driver for
  them yet. A follow-up PR brings one. It bears on #487 (a run that tested
  nothing passes) and #493 (nothing enters through the real keyboard).

## Phone remote

Written before #423 made Run and Live one Show mode: read Run as a show of
a plan, and Live as looking things up in a show. The volume and mute, the
folder tiles and the stage picture that were part of it are dropped, by the
owner's decision of 2026-12-25 (ADR 12 in
[ARCHITECTURE.md](../ARCHITECTURE.md)).

The phone page follows `docs/DESIGN.md` like the dashboard: cards on a
darker ground, states as tints (on stage `tertiary`, next `primary`,
blackout `error`), solid `primary` only for play and the timeline, pills,
Inter, Material Design Icons. It is for Run and Live only.

- **Plan mode:** the phone says the computer is planning, with the plan's
  name and its start time counting down, and offers nothing to press.
- **Strip:** a pill across the top with the mode's chip (Run, Live), the
  plan's name. The section's pace sits under it in its
  own tint ("tight", "over"), as on the computer.
- **Run, stage first:** the stage card (● live, title, the
  timeline with the play button, or the slides as a row of numbers), what
  is next with ○ and its picture, then only Prev and a wide Next (in the
  next tint) in the thumb's reach.
- **The menu rises from the transport** (swipe up or tap its handle) as a
  panel with the strip's shoulders upside down: Blackout (error tint) and
  Clear at its top, then the plan with the desktop's markers, done rows
  dimmed, sections with their pace. Tap a row to pick it; **Show now**
  takes it.
- **A blackout is lifted in one tap:** while the stage is black, a
  "Blackout on · Lift" pill sits above Next, outside the menu.
- **Live starts from sources, not bangs.** Bangs are for the keyboard;
  the phone opens on a tile for each source (the Bible, YouTube, Text, Time,
  Images) under a search of
  everything. A tile sends its bang for you. Each opens a picker made
  for fingers:
  - **Bible:** book (Old and New Testament grids), then chapter, then
    verse, each grid sized from the translation; the steps so far stay
    as pills on top. A passage is two taps, first and last verse, with
    its text shown under the grid before it goes up.
  - **Time:** Clock, Timer, the usual countdowns and the next few
    quarter hours as times to count to: what `!t` makes, as buttons.
  - **Text** a box and Show; **YouTube** and **Images** a search with
    pictures.
  Under the tiles, "Shown this session", each row showing its item again.
- **Live is tap, then Send.** No Next button: a tapped result opens a
  **Send to the stage** bar under it (on-stage tint), and tapping the
  same result again sends it too. Holding it lines it up instead, as the
  dashboard's queue does. What is on stage is stepped
  (a passage's verses, a deck's slides) with ˄ ˅ beside the small stage
  card at the top.
- **One result row for every kind, on the phone and the computer:** a
  16:9 picture on the left, its size in the picture's lower right corner,
  its state in the upper left only when it has one, then the title and
  one line of where it's from and what it is, or the one warning that
  matters in its tint (amber shows but badly, red won't show).
  - Video: first frame, length; ⚠ when smaller than the screen.
  - Online (YouTube, links, web pictures): ☁, since it needs the internet
    throughout. Lantern can't measure the
    connection, so it says where a thing comes from, not how fast.
  - Picture: itself, its pixels; ⚠ and "smaller than the screen" when it
    is smaller than the stage's output.
  - Deck: first slide, "12 slides", the videos inside. PDF: first page,
    "8 pages".
  - Sound: the source's icon, length. Passage: its first words, "3
    verses", how many slides. Time: the time itself.
  - Missing: ⚠ in red, and where it was.
- **Three layouts for results**, switched in the results' header and
  shared by every source, all with the same corner badges and states:
  **List** (the rows above, for reading titles), **Grid** (even 16:9
  tiles, two to a row, title and line under each) and **Shapes** (each
  tile at its real proportions, rows packed edge to edge, the title over
  the picture's foot and left off a tile too narrow for it). The choice
  is kept per source, so pictures can stay in Shapes and a folder of
  hymns in List.
- **The sources' lists for the phone:** a Bible's books and its chapter
  and verse counts, the clock's presets. The sources have them
  (`sources/bible` counts chapters per translation, `sources/clock` scans
  its presets); the remote needs commands to ask for them.
- **Live on the computer first:** the phone does nothing the dashboard
  can't. The dashboard already lines up (the queue) and lists "This
  session" with "Keep as a plan"; its rows still need a click that
  shows the item again, with the ● on the one on stage.
- **Motion** as on the computer: the ring round a step's dot as it goes
  on stage, once; nothing loops.
- **Clicker (to try):** swipe the stage card left or right for Next and
  Prev, with a tick of vibration, for someone walking the platform.
