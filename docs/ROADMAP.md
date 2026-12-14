# Roadmap

What's planned next, split by where the work lives: the **core** (the
`lantern-*` crates: resources, plans, the stage model, the engine), which
any front end can use, and the **app** (the iced dashboard and stage
window). Each item says what it needs from each side. What is done is in
the [changelog](../CHANGELOG.md).

## Root causes

The causes behind many findings at once, from the five-whys passes
([CONTRIBUTING.md](../CONTRIBUTING.md#findings-and-root-causes)), ranked for
fixing: the first is next. Each is a `type:root` issue, labelled `scheduled`
once it is listed here, and each release fixes at least one.

The scored roots below are from #477 and the
[2026-12-14 five-whys scoring record](https://github.com/AlenEngineer/lantern/pull/589#issuecomment-7709172341),
ranked by score with ties broken as
[CONTRIBUTING.md](../CONTRIBUTING.md#findings-and-root-causes) says.

1. #481: A fact several screens need has no query, so each reader works it out its own way (73)
2. #480: Keyboard focus and key routing have no owner (68)
3. #486: The layer that keeps a rule is optional, so most code takes the raw path around it (30)
4. #484: The show log is the authority, but copies kept beside it are bridged case by case (23)
5. #482: Going on by itself has no operation of its own; it borrows the operator's Next (22)
6. #492: The app reaches the session bus, Hyprland and real data by default; isolation is opt-in (21)
7. #568: How code is laid out is review prose with no check, and a should-fix is filed, never fixed (21)
8. #567: The stage keeps no state per picture; loading, ready, failed and memory held are read off which map holds a handle (19)
9. #487: The e2e harness acts on timers and checks nothing, so a run that tested nothing still passes (16)
10. #490: A rule's prose is copied into several docs or tied to code by position, and nothing checks it (16)
11. #488: What must happen when something changes is written at each call site, not tied to the change (15)
12. #483: A renderer owes no page count or first picture by any deadline, so Next can wait for good on a PDF (14)
13. #485: Reading a show log is all or nothing, and errors lose their type and context at each boundary (14)
14. #569: What a press will do is decided once for its words and again for its act (12)
15. #570: Messages to the operator have no owner; each feature keeps its own slot, place and lifetime (10)
16. #493: No test or script enters through the operator's keyboard and widgets (10)
17. #491: No one place decides which show to offer after a crash (9)
18. #571: What the workflow needs to know is recorded nowhere, so each reader guesses from a proxy (9)
19. #572: When a loop, a join or a drawn order ends is decided separately on each path that edits a plan (8)
20. #573: What fits and where things scroll is guessed outside the layout (8)
21. #574: Each script reads a shared format its own way (8)
22. #575: Nobody owns an isolated run's verdict, its folder's lifetime or where its binary comes from (8)
23. #576: Repo docs and issues point at things that exist only on the owner's machine (8)
24. #577: What a resource id means is prose (7)
25. #578: Work on the UI thread has no budget, so it ships unmeasured (7)
26. #489: The desktop switch is replayed from one process's memory on a 5 s guess, with no session-wide owner (6)
27. #504: A fix brief names the case a review saw, not the rule that must hold, so a fix breaks the next path (6)
28. #579: Triage is named, but nobody owns it and its tests aren't written (6)
29. #580: Which CI jobs gate a merge is written twice, by hand (6)
30. #581: When a link a mechanism leans on breaks, it does nothing and says nothing (5)
31. #582: The checks a review runs by hand are thrown away after the PR (5)
32. #583: Identity is read off an attribute that can change or collide (4)
33. #585: Where Back lands across a step was never decided (4)
34. #584: The show format's fixture is kept complete by hand (4)
35. #586: The release check prints claims it didn't check (2)
36. #587: The scripts need tool versions nobody stated or checks (2)

Roots with no scored finding (here all `cause:process`), after the scored roots:

37. #505: Every PR writes to one spot in CHANGELOG.md, and a local-only union merge hides the conflict until GitHub reports it
38. #588: Findings filed from a PR's intermediate head are never re-checked at merge
39. #506: Run cleanup deletes the logs of something nobody has explained, and the quit path logs too little to place a stall

## Stage appearance

**Themes with layers.** *(background colour and image done, app-wide)* A stage theme is a stack of layers, drawn bottom to
top: a background (colour, image or looping video), the content, and
optional overlays (a lower third with the reference or song title, a logo).
- Core: a `StageTheme` in the stage model, saved with the plan (a default,
  overridable per step), so a saved plan looks the same anywhere. The stage
  events carry which theme is active.
- App: the stage window renders the layers; the plan gets a theme editor;
  Settings holds the default theme.

## Plan

- **Ready check:** reading every PDF ahead is still to do.

Left over from the Plan mode rebuild, against its mockup
(`.audit/plan-mode-rebuild/mockup-render.png`, from
`.audit/plan-mode-rebuild/mockup.html`), checked with
`scripts/e2e/gaps.script`:

- Still unlike the mockup: a step's second line says only its kind
  ("text") where the mockup has where it is from and how many slides
  ("himnario · Himno 2 · 4 slides").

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
  before it is shown. Today, once the library is indexed, the app warms its
  files' thumbnails (`thumbs.rs`, kept on disk by path and change time) and
  media lengths (`lengths.rs`) on background threads, behind what a view
  waits on (`library/queue.rs`), and the stage reports a video's duration.

## Phone remote

Written before #423 made Run and Live one Show mode: read Run as a show of
a plan, and Live as looking things up in a show.

The phone page follows `docs/DESIGN.md` like the dashboard: cards on a
darker ground, states as tints (on stage `tertiary`, next `primary`,
blackout `error`), solid `primary` only for play and the timeline, pills,
Inter, Material Design Icons. It is for Run and Live only.

- **Plan mode:** the phone says the computer is planning, with the plan's
  name and its start time counting down, and offers nothing to press.
- **Strip:** a pill across the top with the mode's chip (Run, Live), the
  plan's name and the volume pill. The section's pace sits under it in its
  own tint ("tight", "over"), as on the computer.
- **Run, stage first:** the stage card (picture, ● live, title, the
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
- **Volume as a panel** dropped from the strip's volume pill: the output's
  name, a slider with − and + steps of 5%, and Mute. The pill says
  "muted" in the error tint while it is.
- **Live starts from sources, not bangs.** Bangs are for the keyboard;
  the phone opens on a tile for each source (the Bible, each folder under
  its own name, YouTube, Text, Time, Images) under a search of
  everything. A tile sends its bang for you. Each opens a picker made
  for fingers:
  - **Bible:** book (Old and New Testament grids), then chapter, then
    verse, each grid sized from the translation; the steps so far stay
    as pills on top. A passage is two taps, first and last verse, with
    its text shown under the grid before it goes up.
  - **A folder:** every folder added in Settings → Library is a tile,
    under its label. All folders share one plain screen: a search of
    that folder (its bang, sent for you) over its files listed in
    natural order, so `004` comes before `010`. Only the sources Lantern
    ships get pickers of their own; a user's folder never does.
  - **Time:** Clock, Timer, the usual countdowns and the next few
    quarter hours as times to count to: what `!t` makes, as buttons.
  - **Text** a box and Show; **YouTube** and **Images** a search with
    pictures.
  Under the tiles, "Shown this session", each row showing its item again.
- **Live is tap, then Send.** No Next button: a tapped result opens a
  **Send to the stage** bar under it (on-stage tint), and tapping the
  same result again sends it too. Holding it lines it up instead, as the
  dashboard's standby does (Alt+Enter). What is on stage is stepped
  (a passage's verses, a deck's slides) with ˄ ˅ beside the small stage
  card at the top.
- **One result row for every kind, on the phone and the computer:** a
  16:9 picture on the left, its size in the picture's lower right corner,
  its state in the upper left only when it has one, then the title and
  one line of where it's from and what it is, or the one warning that
  matters in its tint (amber shows but badly, red won't show).
  - Video: first frame, length; ⚠ when smaller than the screen.
  - Online (YouTube, links, web pictures): ☁ until downloaded, ↓ and a
    percentage with a bar while downloading, ● live for a stream that
    needs the internet throughout. Lantern can't measure the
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
  can't. The dashboard already lines up (standby) and lists "Shown this
  session" with "Save these as a plan"; its rows still need a click that
  shows the item again, with the ● on the one on stage.
- **Motion** as on the computer: the ring round a step's dot as it goes
  on stage, once; nothing loops.
- **Clicker (to try):** swipe the stage picture left or right for Next and
  Prev, with a tick of vibration, for someone walking the platform.
