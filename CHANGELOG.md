# Changelog

All notable changes to this project are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Rebuilt the desktop app on Tauri v2 and Svelte 5 with a Center-Stage Plan mode
  (Play, Stage, Backstage), true 1920x1080 scaled Preview/Program monitors, 3-slot
  Overlays (Logo, Alert/Lower-third, Corner clock), instant bang chips, and native
  folder/file pickers.
- `lantern --version` and `lantern --help` answer and exit without reading config
  or touching the desktop; unknown arguments exit with code 2.
- Ending a show with unsaved edits now tells the operator where the show's log is
  kept.
- A lower third's band over a picture is liquid glass: it bends and blurs
  the picture under it, and is tinted only as strongly as its words need
  to read. Its colour is the theme's `primary_container` unless the look
  sets one (**Band** in Settings and in a step's Look); a colour the words
  can't read on turns black or white.
- Every word on the stage has a faint halo, so it reads over any picture.
- On the dashboard, the "Back to now" pill, popover cards, hints and the
  label on a preview's still are glass: what passes under them shows,
  blurred, at their edges.
  A plan or config with a band colour set can't be opened by an older
  Lantern.
- Each show is kept as it happens, in
  `~/.local/share/lantern/shows`. After a crash Lantern comes back where
  the service was, now with the page of a PDF, a video or song paused
  within a few seconds of the point it had reached, and the service's
  clock running from when it started; **Pick up there** puts it back on the projector.
- In Show, unless the plan is unlocked, Ctrl+Z puts back what was on
  before the last thing shown, held as it was; again, it puts the other
  back. The plan's own undo is still Ctrl+Z while it is unlocked.

- The plan saves itself: a moment after each change, before another plan
  takes its place, and when Lantern closes, so a crash or a quit never
  loses the plan. A new plan gets its file once it has a name or a step,
  and one started from a template once it is changed.
  Save shows in the strip only when a change couldn't be written, to try
  again, and leaving such a plan asks to try again, discard the changes or
  keep editing. Ctrl+S still saves at once.
- A step's sound is chosen in a picker of its own: the ♪ "sound…" under a
  selected step, or "Choose…" in Look & timing's Sound, opens a search of
  the library's sounds and videos (↑↓ to pick, Enter to choose, "Take
  sound off" to remove it). Choosing no longer needs a sound picked in the
  search or the library first, and leaves the search, the library, the
  selection and the preview as they were. While it is open no key reaches
  the plan, and Escape closes only it.
- "Text slide" under ADD A STEP opens a box to write words on several
  lines, a blank line before each new slide; Ctrl+Enter adds it after the
  selected step. A text slide's "edit text" opens its words again to
  change them in place, keeping a name you gave the step.
- Search results can be pulled into the plan, as files of the library can,
  one or several picked together; a dragged result makes the same step as
  "Add to the plan". A sound let go on the middle of a picture's row plays
  with that picture ("♪ plays with …"), and on the row's top or bottom edge
  it goes in as a step of its own.

- Undo and Redo buttons (↶ ↷) beside the plan's name, whose hints say what
  they would take back ("Undo: Remove step"), and a "Removed “Prayer”" banner
  with an Undo button after a step is taken off the plan. Every edit of the
  plan is undone the same way, now including its start time, target and
  template, which Ctrl+Z used to skip; typing in one field undoes as one.

- Listen to a sound or a video's sound while planning: the preview has a
  Listen button under a sound file of the library or a plan step, and
  pressed again it stops. It plays on a player of its own, never on the
  stage, and stops by itself when a service starts, Live is entered, or
  the stage plays a sound.
- Pictures and videos say their size in the corner of their picture
  ("1920×1080"), and the preview says it too. One that the stage has
  to blow up to fill the screen it shows on says so in amber, with a ⚠:
  "Smaller than the screen (1920×1080): it will look soft".
- A library folder shows as a list, a grid of even pictures, or tiles
  at their real shapes packed edge to edge (a PDF page tall, a photo
  wide), picked with three icons beside YOUR FOLDERS and kept for each
  folder.
- The phone remote sets the computer's volume. A slider over its
  buttons moves the volume the desktop's own control moves, and the
  speaker beside it mutes and unmutes; moving the slider unmutes. It
  follows changes made at the computer within a couple of seconds. It
  needs PipeWire (`wpctl`), so it isn't on the phone on Windows yet.
- The phone remote works over Tailscale, for a phone that isn't on the
  computer's Wi-Fi: on mobile data, on another Wi-Fi, or on a guest
  Wi-Fi that keeps devices apart. When the computer is on Tailscale,
  Settings › Phone shows a second QR code, "Away from this Wi-Fi: over
  Tailscale", with the computer's Tailscale address; the phone needs
  Tailscale on and signed in. Without Tailscale, Settings › Phone is as
  before.
- Picking YouTube videos without a key: with neither a key nor yt-dlp,
  `!yt` offers "Pick on YouTube", which opens YouTube's own search for
  what was typed in a window of lantern's, on the dashboard's screen. A
  video clicked there isn't opened: it lists under YouTube in lantern,
  with its title, to preview, take or add to the plan like any result.
  A strip over the page says what was picked; Done closes it. The window
  stays on YouTube (and Google's sign-in), keeps its cookies, and
  lantern draws nothing on YouTube's page.
- Setting up a YouTube Data API key is easier, in Settings → Library →
  YouTube. "Check key" asks YouTube once (1 unit of the key's quota)
  and says what it found: it works; the key doesn't have the YouTube
  Data API turned on (with a button to the page that turns it on);
  it isn't a valid key; it's limited to other APIs or apps; today's
  searches are used up; or YouTube can't be reached. A key pasted whole
  is checked at once. Under it, three steps to make a key, each with a
  button to its Google Cloud page. `!yt` searches say the same when the
  API refuses them.
- `!yt` with nothing set up offers "Search on YouTube in your browser":
  YouTube's own search for what was typed, to paste a video's link back
  from.
- YouTube videos play in YouTube's own player, which lantern-web, a
  program beside lantern, shows full screen over the stage while the
  stage is open. Play, pause, jumps, fades, blackout and the plan going
  on at a video's end work as with any video; the dashboard shows its
  still, marked "in YouTube's player". It needs the internet while it
  plays, shows YouTube's own controls for a moment after a jump and any
  ads YouTube plays, and isn't laid out beside or under another thing
  yet. A video YouTube won't play outside its site says so, or goes
  through yt-dlp with "YouTube first, then yt-dlp". A link's start time
  (`t=`) is kept.
- A pasted YouTube link in a plan gets the video's title and channel,
  where it used to say "YouTube video <id>". A step still named after
  the video follows its title; one you named keeps your name.
- YouTube's titles in plans are kept no longer than YouTube's terms
  allow: one more than 30 days old is fetched again, as a plan opens and
  for every saved plan as Lantern starts, and one that can't be fetched
  goes back to "YouTube video <id>". This doesn't count as a change to
  save.
- On Windows, settings and plans live in %APPDATA%\lantern and what can
  be made again (thumbnails, converted decks) in %LOCALAPPDATA%\lantern;
  a path starting with ~ means the user's folder.
- Windows, a first step: the app builds and passes its tests on Windows,
  checked on every change. Running it there comes next.
- A Windows download: lantern.exe in a folder with what it needs beside
  it (GStreamer for video, poppler for PDFs), so nothing else has to be
  installed. Each release carries it as a zip. LibreOffice, for
  PowerPoint files, and yt-dlp, for YouTube, are still installed apart;
  a yt-dlp.exe put in the folder is used. The dashboard's font, Inter,
  now comes with the app, so it looks the same where Inter isn't
  installed.
- A presentation or PDF opened into pages remembers its file as it was.
  When the file changes on disk (the deck saved again), its first page
  says so ("The file changed. Take it in"); pressed, the file is read
  again: the pages show it as it is now, pages it gained come at the
  end of its section, and pages it lost go.
- A background track: a sound set on a step to keep going under the
  steps after it, as "is a background track" in its card, plays apart
  from what those steps play. A step with a sound of its own, played
  apart or its video's, is heard over it: the track goes down under it
  over a moment and comes back up after, so two sounds play at most.
  The dashboard shows it on a line of its own ("background track · from
  Bienvenida · lowered"), and its line beside the rail fills in Run.
  Plans saved with a sound set to play lowered under a sound open with
  it as their background track.
- The picked step's card lays out what it shows: alone, side by side,
  or with a lower third. What goes with it is the picture or text
  picked in search or the library ("Use picked"), or a quote typed in
  the card. A row laid out says so under its name ("Beside it: …",
  "Lower third: …").
- A step can lay out what it shows with a second thing, a picture or a
  text: side by side (a verse and a quote, two pictures), or in a band
  across its foot (a verse over a picture or a video). The stage draws
  it, and the dashboard's live picture shows it the same. A picture
  shown in a step's place, or laid out with it, is kept loaded with the
  plan. Saved plans open as they were.
- The line of a sound that keeps going is pulled by its foot, like a
  section's foot: let go over a later step, the sound keeps going to
  there; over its own step, it plays for that step alone. Above its
  step it is refused and says why.
- What a step plays apart from its picture can fade on its own: its
  card sets it to fade with the picture, as before, or on its own with
  a fade in and a fade out of its own. Going on, it fades out over its
  own time as soon as the picture begins to fade out. Saved plans open
  as they were.
- In Run, a sound that keeps going has its line beside the rail too,
  from its step to the last it keeps going under; while it plays the
  line fills on the sound's own clock, the rest faint.
- The dashboard says what plays apart from the program under what is
  on: its name, how far it has played, and whether it kept going from
  an earlier step or plays lowered. A step's own sound playing apart
  says how far it has played on its row.
- A step whose own sound plays apart from its picture (a song under a
  still) goes on by itself when that sound ends, where the step is
  joined to the next; its length no longer moves it on first. Under a
  video of its own, the video's end still moves the plan.

- What a step shows can come from elsewhere: another picture in its
  place, the picture that was on kept, or nothing, while the step's own
  sound plays (a song under a still, a video heard over the picture
  before it). A step can be silent. A sound set on a step can keep going
  under the steps after it, up to one; under a step with a sound of its
  own it fades out, stops at once, or plays on lowered, as it is set.
  Saved plans open as they were. The picked step's card sets where its
  picture comes from (its own, the picture picked in search or the
  library, what was on, or nothing) and its sound (its own, the sound
  or video picked, or none); a row that mixes says so under its name.
  Any step can have a sound set, a video too. Its card sets how far that
  sound keeps going and what it does under a step with a sound of its
  own; a blue line beside the rail runs from its step to the last it
  keeps going under, and the rows under it say so.
- A presentation or a PDF in the plan opens into its pages: its ring
  says "Open it into its 18 pages", and it becomes a section of them,
  one step each, sharing the deck's time. A picture can then go between
  two pages, a sound after the last, a page can be skipped or looped,
  as with any steps. While planning or, unlocked, in a service; not the
  one on the projector.
- With Shift held, the box that picks steps can be pulled from a row
  too, so it works in a plan pane full of rows.
- Under the plan's name, a bar with a part for each of its sections, in
  the section's colour: as wide as its time, as full as its steps make it,
  red when they run over. A plan with no goal of its own is held against
  what its sections' times come to.
- Search results can be picked together, as library files can: Ctrl and
  a click adds one or drops it, Shift takes all from the picked one.
  "Add 3 to the plan" (or Ctrl+Enter) puts them in, in their order,
  picked together.
- A search result added to the plan travels from the results to its row,
  which grows in to take it.
- A move that changes what goes on into what draws the new line in, and
  the dots it joins flash once.
- What is taken to the projector comes into the live monitor from the
  side of Up next, a little smaller, and settles.
- What a fill proposes drops in, one after another; accepted, the new
  rows' dashed outlines fade into plain rows.
- An edit that puts a section over its time shows it: the time on the
  section's header turns red.
- When a service goes back round a loop, a light runs back along the
  loop's line and its round count lights up as it changes.
- The section something carried would go into is lit, from its header
  to its last step.
- Rows taken away close up where they were, and rows Ctrl+Z (or redo)
  puts back grow in.
- A step can fade in and fade out. The card under a picked step, or the
  ring on its dot, sets each in seconds, a second less or more with − and
  +. A sound fades how loud it is; a picture, a video or slides fade to
  the stage with nothing on. Next on a step that fades out fades it out
  over the same time, and the plan goes on once it has; Next again while
  it fades goes on at once. A step cut off at a time of day fades out the
  same way. In the plan, a small ramp before a step's length says it
  fades, up where it fades in and down where it fades out, and in a
  service the line of the step on stage thins away as it fades out.
  Plans saved before load as they were.
- Saving turns Save into a tick for a moment. A plan that becomes empty
  has its + breathe three times, then rest.
- Several files of the library can be picked together: Ctrl+click adds
  or drops one, Shift+click takes all from the one picked to it. Carried
  into the plan, they go in together in the library's order, a place
  opening for each, and stay picked there.
- A picked section's card sets what the mockup has: the time it is
  given, a minute less or more with − and + (or typed); a time of day it
  should be over by; and the time it takes, with how far that is from its
  time, and when it is expected to end, in red where that is past its
  time of day. The time of day shows on the section's header too.
- A section's head (the top of its header) can be pulled too: up, it
  takes in what comes before
  it, a section whole; down, it lets go of its first steps, which stay in
  the section round it. It shows what it would make as it is pulled, and
  goes back where it can't start there.
- Delete takes away what is selected, whatever it is: the steps picked
  together, the selected step, a section's header (its steps stay; with Shift they
  go too), or a loop or drawn order whose line was pressed (its steps
  stay). Ctrl+Z brings it back.
- Ctrl+D copies what is selected right after it, and selects the copy:
  a step, steps picked together, or a section with all it holds; a loop
  or a drawn order wholly among them comes with them. Ctrl and a click on
  a section's header adds the section to what is picked, so several can
  be copied.
- A section's foot (the strip under its last step) can be pulled: down,
  it takes in what comes after it, a section whole; up, it lets go. As
  it is pulled the plan shows what
  letting go would make, in the colour of what is wrong where it can't
  end there. A grip at the foot shows where to take it.
- Notes for the operator, on what they are about: a step, steps picked
  together, a section, a loop or a drawn order. Each shows as a small
  numbered mark where it is (the same number wherever one note is);
  pressed, it opens, to be read and written, with a thread to each thing
  it is on. One is made from the ring of what it is on, from a picked
  step's or section's buttons, or beside the steps picked together. In a
  service, what is noted of the step that is on is said under it, and
  what is noted of the next step under Up next. Notes kept on steps
  before are read as these.
- A length can be typed in hours: `3h`, `3h15` (or `3h 15m`), `45m`, or
  as a clock with hours, `1:02:03`. A number alone is still minutes and
  `4:30` still four and a half.
- A box pulled over the plan from where there is nothing picks every step
  it is over, as on a desktop. A press on nothing lets go of whatever was
  picked, and closes its card.
- Templates: ☆ makes a saved plan a template; clicking it in the list
  starts a new plan with its order of service, dated today.
- Ctrl+Z takes back the last edit of the plan: a removed, added, moved or
  renamed step, a changed length.
- **Plans is the plan pane's home.** With no plan to reopen, Lantern starts
  on the list: the plan that's open, templates, **New plan** and your saved
  plans. A new plan starts on its name. **‹** beside the name goes back to
  the list, and **Add step** at the end of the plan replaces the four
  buttons at the bottom.
- Keys can be changed: a **Keys** section in Settings, or `[keys]` in the
  config (`new = "ctrl+t"`). Buttons, tooltips and hints show the keys in
  use.
- The plan pane works from the keyboard. Without a search, ↑ ↓ move
  through the plan's steps, or the saved plans in the list, and Enter shows
  the step or opens the plan. Ctrl+N in a plan opens **Add step** (↑ ↓
  choose the kind, Enter adds it); in the list it's still a new plan. Esc
  leaves the list for the open plan.
- The search opens on a key, Ctrl+K, in the middle pane. Esc empties it and
  then closes it; closed, the middle lists the keys as they're set. Typing
  outside the search no longer goes into it.
- The stage pane shows only once something is on stage, lined up, or coming
  next in the plan.
- Del removes the selected step.
- Steps are edited in their own row. Selecting one no longer opens a strip
  under it: F2 (or the pencil) turns the name into its field, a click on
  the length or a section's time turns that into its field, and the
  selected row carries its own small buttons (go on when done, rename, ↑ ↓
  ✕). Enter or Esc is done. The pink line shows only while a search has a
  result to add, across the plan where it would go.
- **⋯** in the plan's header opens the plan's own settings: its name, its
  look, making it a template, **Duplicate** and **Delete**. It replaces the
  Look button and the step count, so the name has the header's room; "3
  of 7" still shows while the plan runs.
- Settings show one part at a time, picked from a list (This plan, Stage,
  Output, Library, Appearance, Keys), and take the stage pane's room as
  well as the middle's. A key is changed by clicking it and pressing the
  new one; ↺ puts the usual key back.
- The plan and stage panes can be resized: drag the line between two
  panes, or double-click it to let the pane size itself again. The widths
  are remembered. The list of the settings' parts is narrower.
- A plan can have folders of its own (**Its folders** in the plan's
  settings): media only that plan needs, searched while it's open and
  not after. They're saved in the plan.
- A plan can pick its Bibles (**Its Bibles** in the plan's settings): the
  ones it searches, out of those in Settings. All of them until one is
  picked.
- A plan can have a start time (**Starts at** in the plan's settings).
  Sections still to come say when they're due, the header counts down to
  the start, and once the service runs it says how far behind or ahead of
  that schedule it is.
- **Standby**: Alt+Enter keeps the result you're looking at ready under
  the plan's steps without putting it in their order, for a spare song or
  a notice. A click lines it up, a second click or Enter shows it, and the
  plan keeps its place. ↓ past the last step reaches it; ✕ or Del takes
  it off. Saved with the plan.
- The open plan's pictures and PDF pages stay loaded while it's open (up
  to 512 MB of them), so any step or standby item shows at once, in any
  order. Videos are still made ready one step ahead.
- A plan can be taken or sent to another computer as one file. **Export**
  in the plan's settings puts it and its media (the files it shows, its
  own folders, its look's image, its downloaded YouTube videos) into
  `<plan>.lantern` in Documents, a zip; **Import a plan** in the list of
  plans finds exported plans there, in Downloads and on what's plugged in,
  copies the media in and opens the plan.
- **Glass**: Settings → Appearance lets the desktop show through the
  dashboard, from solid to 80%, with a switch for blurring what shows
  through. The stage stays solid.
- **A new layout.** A strip across the top holds the plan's name, the
  running section's time, how the service stands against its schedule, the
  time of day, Search, what isn't ready, the stage's screen, Blackout and
  Settings. The plan is on the left and the stage in the middle: what the
  audience sees, large, with what comes next beside it. Ctrl+K drops the
  search from the strip, with the result you're looking at under the list.
  The list of keys in the middle is gone (they're under Settings → Keys).
- A plan step is one line: its mark, its name, and at its end the one
  thing worth saying of it (what's wrong, how far the stage is into it,
  its kind, or its length). The selected step opens a second line with its
  buttons. Steps and standby items no longer carry a thumbnail.
- A YouTube video shown outside the plan plays straight from YouTube and
  leaves nothing on disk; the plan's are still downloaded ahead of time.
  It can be paused, scrubbed and replayed, and is downloaded instead if it
  can't be streamed. Settings → Library → YouTube turns it off.
- **Time on stage**: `!t` finds a clock, a timer that counts up, and
  countdowns (`!t 7` for seven minutes, `!t 10:30` to count down to half
  past ten). They're shown, planned and kept on standby like anything
  else, in large figures.
- While a Bible passage is on stage, its lower right corner says the
  verse it's at and the Bible ("Juan 3:17 · RVG"). Settings → Stage →
  Verse hides it.
- `!x` shows what you type after it: `!x Bienvenidos`. ` | ` starts a
  new line and ` || ` a new slide.
- The strip has a button for each source: the Bible, YouTube, folders,
  images, time and your own text, and a folder's own bang as `!h`. A
  button opens the search on that source, as typing its bang would.
- Live YouTube videos play. A video that is live now plays as it comes, at
  720p, off the plan or in it: its step says `live` where a download would
  show, and the time under it says `live`. It can't be scrubbed, and it
  isn't downloaded. Live videos used to fail with "Requested format is not
  available".
- **A remote on your phone.** Settings › Phone turns it on and shows a QR
  code; the phone's camera opens a page, with nothing to install. It shows
  the plan, what is on stage and what is next, the section's time and how
  the service stands, and it has Next and Previous, play or pause, the
  time bar, Blackout, Clear, and any step of the plan two taps away. The
  phone and the computer must be on the same network. Off until you turn
  it on; `remote_port` in the config changes its port from 7373.
- The phone remote searches. The magnifier opens a search of everything
  Lantern has: type a verse, a hymn, a file's name or a link, or start
  from a button for one kind of thing (`!b`, `!yt`, `!x` for text you
  type). Tap a result, then **Show now** or **Add to plan**. It is the
  phone's own search: nothing appears in the dashboard's box.
- The phone remote shows the stage. The eye puts a picture of what the
  audience sees above the title, new about once a second, video frames
  included. Lantern makes the picture only while a phone is showing it.
- A folder can have a **names file**, for files named by number or code: a
  line for each, its name, a tab, its title (`004<tab>Himno 4 · Alabanzas
  sin cesar`). Set it under the folder's path in Settings, or with
  `names = "…"` in the config, and the files are shown and found by
  their titles.
- **PowerPoint files show as slides.** A `.pptx`, `.ppt`, `.ppsx`, `.pps`
  or `.odp` is stepped through like a PDF, with its first slide as its
  thumbnail. It needs LibreOffice, which turns the file into pages the
  first time it is shown; animations and transitions don't play.
- **A deck's videos.** When the slide on stage has a video kept in the
  `.pptx`, a YouTube video or a link to a picture, a button under the
  slides shows it. Next then goes on to the following slide, and Prev back
  to the one it was on.
- The phone remote shows a deck's videos: the slide on stage lists what it
  plays or links to, a button each, and **Back to slide N** returns from
  it. Next and the back arrow do as they do on the computer.
- **Sound files play.** An `.mp3`, `.wav` or other sound file goes on
  stage like anything else, with a timeline, and what was on stage stays up
  while it plays: slides, a passage, a picture. A sound kept in a `.pptx`
  gets a button on its slide.
- Slides go on turning under a sound: with a sound playing over a deck, a
  PDF or a passage, Next and Prev step its slides, and the plan moves on
  only after the last one. The slide strip stays, and the sound's line
  says what it plays over.
- **A step can bring its own sound**: music under a passage, or under the
  last slides of a deck. Select the step, pick the sound in search, click
  the note on the step's row, and set the slide it starts at. It plays over
  the step's slides as they turn and stops with the step.
- **Three modes: Plan, Run, Live**, switched at the top. Planning never
  reaches the projector. A running plan is locked, and **Unlock** (Ctrl+E)
  lets what is still ahead be changed until the service moves on. Live has
  no plan, lists what was shown, and can save it as one.
- **The plan pane is a tree while planning**: the open plan, its sections
  (an arrow folds one away) and their steps, and under them the other plans
  and the templates, a click from being opened in its place.
- A step shows what is inside it, under its row: the videos, sounds and
  pictures on a deck's slides, by slide, and the sound that plays with the
  step. In a run, the slide the service is on is lit.
- **The library is a tree beside the plan** while planning: the media
  folders and their files. A click looks at one on this screen; a double
  click or Enter adds it to the plan after the selected step.
- **Replace a step with what is picked.** With a step selected and a
  search result or a library file picked, a button puts the pick in the
  step's place: it keeps its position and its sound, and takes the new
  name unless you had named it yourself.
- The lines inside a step go to their slide: in a run the slide goes on
  the projector, and while planning it is looked at in the preview.
- The library's folders nest as they do on disk, and a **filter** box at
  its top narrows it to the files whose name or folder has what you type.
  A folder shows all its files, not the first 200.
- **Drag a file from the library into the plan.** A gap opens where it
  will land, above or below the step under the pointer.
- **A service cut short is picked up.** Closed or crashed mid-service,
  Lantern comes back in Run with the plan waiting at the step and slide it
  was at; nothing is shown until **Pick up there** (PgDn).
- A step under the pointer offers what can be done to it: **✕** takes it
  out, and with something else picked, **Replace** puts that in its place.
  Tips wait a moment before they show, so passing over a button shows
  nothing.
- The step that goes on the projector rings once: its dot glows and its
  row is lit a shade more, then both settle. When the phone moved the
  stage, the stage says **from the phone** for two seconds, so whoever is
  at the keyboard knows it wasn't them. **Motion** in Settings (or
  `no_motion = true`) turns the moving off.
- A refusal can be seen. When a mode won't do what was asked (an edit to
  a locked run, something for the projector while planning), the mode's
  note says why, lit, and shakes once. Pulling at a step the run won't let
  move does the same, under a "not allowed" pointer.
- A step that was just added, replaced or dropped in its new place
  flashes once, so the eye finds where it went.
- The mode switch's lit pill slides to the mode and takes its colour. A
  section's steps close under its heading and open again, and the gap
  where something dragged would land opens instead of appearing.
- A section's heading under the pointer shows **✕** too. Every button
  with a key says it when the pointer rests there: Search, Blackout,
  Settings, Save, Clear the stage and play/pause now do, like the rest.
- A file outside the media folders can go in a plan: paste or type its
  path in the search, or paste a file copied in the file manager. The
  step then offers **keep a copy**, which copies the file to where Lantern
  keeps plans' media so the plan doesn't depend on the original.
- **Space goes on.** With the search closed, Space is next: the big key
  for the thing done most. In an open search it still types, and right
  after letters typed into a closed search it is let go, so a search typed
  by mistake never moves the service.
- Ctrl+Shift+B clears the stage. It had a button and no key.
- The modes have keys: Ctrl+1 is Plan, Ctrl+2 starts the service, Ctrl+3 is
  Live. In a run, Ctrl+1 pressed twice ends the service. A key that can't
  go where it points says why, as the buttons do.
- The trees work from the keyboard. While planning, → opens a section and
  then steps into it, ← closes it, and from a step goes up to its heading;
  ↑ ↓ pass over a folded section's steps. Home and End go to the first and
  last row. F6 gives the arrows to the library, where the same keys walk
  its folders and files and Enter adds the file to the plan. In a run and
  in Live, → ← are still next and back.
- Ctrl+Shift+Z does again what Ctrl+Z took back. A new edit of the plan
  ends what can be redone.
- Buttons no longer carry their keys in their labels: Unlock, New plan,
  Add to the plan, Show now, and Save and Close in Settings say their key
  once the pointer rests on them, like the rest. A key stays in sight
  where the words are the instruction ("Ctrl+Enter adds here"), and on
  **Next step**, which now names Space.
- Buttons no longer carry their keys in their labels: Unlock, New plan,
  Add to the plan, Show now, and Save and Close in Settings say their key
  once the pointer rests on them, like the rest. A key stays in sight
  where the words are the instruction ("Ctrl+Enter adds here"), and on
  **Next step**, which now names Space.
- **The stage opens when it is needed.** Lantern starts with the dashboard
  alone; the stage window opens with **Start the service** or in Live and
  closes on the way back to Plan. A screen button in the strip, and F7,
  open or close it by hand until the mode changes. Closing the stage
  window no longer closes Lantern.
- Closing the dashboard while the projector is in use asks first: it has
  to be closed twice within four seconds. With a service or Live going and
  the stage window closed, its button is red and the live picture says
  "the stage is closed".
- Less standing text. The line over the plan pane no longer describes the
  mode: it shows only when something is refused, and in a run it holds
  Unlock. The preview is headed just "Preview", the empty preview and the
  empty Live list say nothing, and what each Settings section is about
  shows when the pointer rests on its title.
- A video on the projector plays in the dashboard's live picture too,
  not as a still: it is the same player, drawn twice. With the stage
  window closed the video still plays there and its end is still noticed.
- **The stage knows where to go.** A preferred screen is kept by its make
  and model, and while it is connected the stage is open on it, from the
  moment it is plugged in. Otherwise the stage opens with a service on a
  screen the dashboard isn't on, and a stage moved by hand is remembered
  for that set of screens. With one screen there is no stage window: the
  live picture is the stage. A stage whose screen is unplugged mid-service
  closes, and the live picture says the projector is gone.
- The screens stay on while it shows. With a service running or anything
  on the projector, Lantern asks the desktop not to idle, and lets go when
  the service ends and the stage is clear.
- Notifications wait for the length of a service, on desktops whose
  notification service can be asked (`Inhibit`, as in KDE). For the
  others, `on_service_start` and `on_service_end` in the config name a
  command to run as a service starts and as it ends.
- A look round as a service starts. If a step of the plan won't show, the
  sound is muted or at 0, or sound goes to a different output than last
  service, **Start the service** says so first, with **Start anyway** and
  **Not yet**. With nothing to say, the service starts as before.
- The look round remembers where sound went for each set of connected
  screens. Rehearsing at home on the speakers no longer makes it warn at
  church, where the projector is plugged in, or the other way round.
- Sections inside sections, three levels deep. **Alt+→** puts the selected
  section inside the one before it and **Alt+←** moves it out a level; the
  same two arrows are on a selected section's row. A section holds the
  sections in it: folding, dragging and its time count them all.
- A section or a step can change the look it is given: a `look` on it in
  the plan file sets only what it names (background, image, text colour,
  font, sizes, dim, the reference line), and the rest carries down from
  the plan and the sections around it. There is no panel for it yet; the
  dashboard and the stage already follow it.
- Flow, in the plan file for now. A step, a section or the plan can
  repeat (`"flow": {"repeat": {"times": 2}}`, `"forever"`, or
  `{"until": "10:30"}`) and a section or the plan can shuffle its steps,
  drawn afresh each round. Going on by itself carries down: set on a
  section or the plan, its steps do it unless one says otherwise. Space
  follows the flow, innermost repeat first, and Up next shows what will
  really come.
- A rail down the left of the plan's steps shows how it moves: a filled
  dot joined to the next step goes on by itself, a hollow one waits. A click
  under a dot joins or parts two steps, in place of the **auto** switch.
  In a service the rail is grey where it has been, the stage's colour
  where it is (the line fills as the step plays), and ringed at what is
  next. Step numbers and the ↦ mark are gone.
- Flow has its buttons. A section, and the plan on its row at the top,
  shows three: its steps go straight on or wait, it repeats (once, ×N, ∞ or
  until a time), its steps are shuffled. A step has repeat among its
  actions and wears a mark when it comes again.
- How long the plan takes, large, over the plan: the total, a target for
  the whole service (◎) with how far over or under it is, what the steps
  themselves add up to, when it ends, and a bar with a part for each
  section. What repeats a number of times counts that often, in the total
  and in each section's time.
- A panel beside the preview with three lenses. **+** is the library, as
  before. The sliders edit the look of what is selected (a step, a section
  for everything in it, or the plan), each value saying which level it
  comes from, with **set here ✕** to give it back. The tick shows what
  isn't ready, each section against its time, and where sound and the
  stage go.
- Rehearsal. ▶ on the plan's row or a selected section walks it through
  in the preview as the service would take it, following its flow, with
  nothing on the projector: pause, on to the next (Space), a speed for its
  clock, stop, and at the end how long it took.
- The plan pane redrawn as an outline. A section is one line: name, a bar,
  `9/15`, how it moves, ▶. The time row leads with what is planned so far
  against the target, with what is left under it. A selected row stays one
  line and shows its actions at its end under the pointer. The preview and
  the side panel are a card each, the lenses one switch, and the preview
  wears a mark for "not on the projector". Gone from the plan view: the
  plan's title row, "unsaved", the other plans and templates under it,
  the standing fold arrows and the words "Add step".
- How often something comes is chosen on a card of its own, at the top of
  the side panel: a switch with four places (once, ×, ∞, until a time), a
  stepper for the number with what it comes to ("5:15 × 2 = 10:30"), or a
  field for the time. A selected section's row keeps still under the
  pointer, with its actions on a second line.
- A dotted line curls back on the rail beside the steps of a section, or
  a plan, that repeats: from its last step, out and up, into its first.
- The plan pane in a service. The row over the plan shows how long the
  service has run, its target, how late or early it runs and when it is
  now expected to end. A section that is over folds to one grey line with
  how long it took; the one the service is in has the stage's colour and
  says which round of a repeat it is on; one to come says when it is due.
  **Up next** wears the rail's ring and a countdown.
- A download under way is a ring that fills, at the end of its step's row
  and in the Check lens, in place of "downloading 40%". The Check lens has
  no headings: section times read `9/15` with a clock, sound is a
  loudspeaker with its volume as a bar, and no projector is a struck
  screen.
- Rehearsal says which step of how many it is at ("2 / 4"), dims the
  steps it has been through, and lights the section being rehearsed.
- The step that is up has a standing ring round its dot on the rail.
- The rail's three marks are named once at the foot of the plan.
- The length of a video or sound file is measured once, silently and off
  to the side, and kept (`lengths` in the data folder). A step shows its
  real length before the stage has loaded it, and the plan's times add
  up sooner.
- The choosing behind autofill (no panel yet): from a list of lengths it
  picks what comes to a time, a number of things, or both, within a
  margin that may run under, over, either way or not at all; in the
  order held, drawn at random, or with what is used most likeliest.
- Lantern keeps what went on the projector in a service or in Live, and
  on which day (`usage` in the data folder, on this machine only), so
  that filling a section can prefer what is usually used.
- Autofill. A selected section has a fill button: ask for a time, a
  number of things or both, from a folder of the library, by kind, in the
  order held, at random or by what you usually use, within a margin. It
  proposes rows under the section; keep some, leave some out, draw again,
  and the tick adds them as steps.
- Drawing again in autofill gives other things even when nothing comes
  to what was asked: a draw may then stand a little further off than the
  nearest there is, and still says by how much.
- What autofill proposes looks proposed: its rows and their dots have a
  dashed outline, and over them a bar shows what the section holds, what
  would be added (hatched) and the room left of its time.
- The dashboard's short motions run on iced's own animations. They look
  and time the same as before.
- A plan's own settings are in the plan: click its name and a panel opens
  beside it with its name, start, target, template, its media, its look
  (each value default or set here), a copy, export and delete. They are no
  longer a part of Settings, which keeps what holds for this computer and
  for every plan. A plan's look can set its picture too, as a step's or a
  section's can.
- Settings are this computer's, and take the whole window: a list in two
  groups (This computer: Screens, Library, Appearance, Keys, Phone,
  Service; Every plan: Default look) with the part on show named over it.
  Screens shows each screen with what is on it, the screen the stage
  prefers as a list, and a switch for keeping the screens on
  (`no_keep_awake`). Service has the commands run as a service starts and
  ends, which were only in the config file.
- Dragging a section left or right puts it inside the section before it,
  or takes it out a level: the gap slides in and out, marks under it show
  the levels it could take, and the section it would be a part of lights
  up with a line down its side. A step's gap is as far in as where it
  lands. The card under the pointer rises as it is picked up.
- The rail is worked by hand. A dot pulled up to another step's draws a
  loop back to it: those steps come twice. The loop has no name and no
  heading, only its curl, which says how often it comes; round all a
  section holds, it is the section that repeats; it can't cross a
  heading. A dot pulled down joins the steps between, each going on into
  the next. A right click on a dot, on the line between two steps or on a
  curl opens a ring of what that one can do, with how often it comes in
  an outer row. Plans keep a loop as a section that ends at a step
  (`through`).
- Pulled down the right side of the dots, three steps or more come in an
  order drawn afresh each time: a line that wanders, on the right of the
  dots, as a loop's is on the left. Every line says what it is set to in
  a gap at its middle: a loop how often (`×2`, `∞`, `10:30`), a drawn
  order its crossed arrows. A loop can go round a drawn order, and one
  group can be both.
- A section has a dot on the rail by its name. A click folds it; a right
  click, there or anywhere on the heading, opens what holds for all of
  it: every step goes on, it comes again, a drawn order. Each ring holds
  only its own: a loop's line how often, a drawn order's line the one
  button that takes it away. The three small buttons on a section's
  heading are gone; marks beside its name say what is on.
- How often something comes is set in one place, the ring: a number of
  times with fewer and more, until you move on, or until a time of day
  typed there. The ring opens from a section's heading and from the
  plan's own row too. The card of choices that opened from a repeat
  button is gone, and those buttons are a click on and a click off.
- Coming again until a time of day ends one of three ways when the time
  comes: there and then, cutting off what is on; with the step that is
  on; or with the round, as before. The ring says what each comes to: how
  many times round, when it ends, and how far past the time or how far
  into the step that is cut. A section that comes again until a time
  says by its name how many minutes past it runs. Kept in a plan as
  `ends` (`step`, `sharp`).
- Inside: the dashboard's small parts (pills, chips, the switch, the
  switch with several places, the line, the swatch, the bar) are made once,
  in one place, and the look's fields are one set shown by the Look lens
  and the plan's panel alike. Nothing looks different, but for the plan
  panel's look fields, which are now the same size as the Look lens's.
- For extension authors: a resource can say which folder it was found in
  (`Resource::folder`, a `FolderPath` of the folder's label and its
  sub-folders), and local folders fill it in for every file. A `Query`
  can be scoped to folders (`Query::with_folder`), and `Searcher::folders`
  and `Searcher::folder_resources` list the folder tree and what is in
  each folder. Plans saved before keep working.
- Dragging a folder from `YOUR FOLDERS` into the plan creates a bounded
  section named after the folder holding its files, while clicking the
  folder still folds and unfolds it.
- Plan files carry an explicit `schema_version` (legacy files load as v1
  and unknown future versions fail with a clear error), `Plan::settle`
  returns a structured `SettleReport`, and `lantern-orchestrator` and
  `lantern-engine` expose typed `PlanCommand` operations with dry-run
  `preview_command` and `apply_command`.

### Changed

- Run and Live are one mode, **Show**, and the switch is **Plan | Show**
  (Ctrl+1, Ctrl+2). Lantern opens in Show, ready to look something up and
  show it. From Plan, **Play the plan** (asked twice) shows the open plan.
  The search box says what Enter does: **Enter shows it** with no plan or
  in a plan's live slot, **Enter lines it up** in a plan, where a second
  Enter shows it and Space keeps following the plan. After a detour the
  next press says **Back to the plan** and goes back to where the plan
  was. **End the show** (asked twice) asks to keep changes made to the
  plan during the show in its file, and a show with no plan asks to keep
  what it showed as a plan (also **Keep it as a plan**, Ctrl+S, mid-show).
  The answer is kept in the show's log, and in Plan every show not
  answered yet is listed with **Keep** and **Let go**, after a restart
  too.
  **Undo take** names what it puts back. In a config, `live-mode`, or else
  `run-mode`, is read as the new `show-mode` (Ctrl+2). Where Lantern
  can't list the screens (Windows, X11), opening in Show leaves the stage
  window closed until something is shown or a plan is played.
- Show is laid out as a spine: the plan (or, with no plan, what was
  shown) runs down the middle, and what is on the projector is an amber
  card on it with its pages to click, the one on stage marked live and
  the one the next press shows marked next. Under it come what is lined
  up, the search, the way back to the plan after a detour, and **Next
  press**, saying in words what PgDn or Space will do. What is on stays at
  one reading height as the show goes on, and **Back to now** (Home)
  brings it back after scrolling. A slot for searching opens its search
  in its card. The projector, what is on in words, **Clear the stage**
  and the preview of the next press are a column on the right; the plan
  pane, the stage pane and the floating search of Run are gone. With no
  plan the strip says **Unsaved show · Ctrl+O**, and Ctrl+O lists the
  plans on the spine: Enter plays the one picked. A plan's name still
  being typed is kept on switching to Show.
- While the projector is black, Next and Back (PgDn, PgUp, a clicker) only
  lift the black, onto the same slide: they no longer move on behind it,
  and a video ending behind the black no longer takes the plan on.
- **Back to the plan** returns to exactly where the plan was left: the
  same step, slide or page, and a video or song paused at the point it had
  reached, rather than the step shown again from its start.
- Enter on a search result shows it at once in Live and in a run's live
  slot; elsewhere in a run it is still lined up first.
- Edits made while a service runs change that service's copy of the plan,
  never the plan's file, which stays as it was prepared. Joining steps to
  go on by themselves, loops and drawn orders, the look, standby, folders
  and Bibles can no longer change while it runs. What a live slot
  showed is kept with the service, not written into the plan.
- What has been used, for filling a section, is read from the services
  kept; the `usage` file older versions wrote is still read, never written.

- Opening another plan with unsaved changes asks whether to save them, discard
  them or keep editing, for a plan with a file too: it no longer saves it
  without asking. **Make a copy** no longer saves the original first.
- Lantern writes a plan's file only when you save it. Reopening the last plan
  at startup no longer rewrites `last-plan`, and YouTube titles fetched again
  are kept in `youtube-titles.json` beside the plans instead of being written
  into saved plans; a plan takes them as it opens, without showing as edited.
- **Every way into a service asks twice, and a service starts waiting at
  its first step.** The strip's Start the service and its key (Ctrl+2)
  now ask twice like the Run pill ("Again to start"). Once started,
  nothing is on the projector and nothing plays until the operator
  presses Begin (Next): the first step is lined up as Up next instead of
  going on, and its sound, at once.
- The library's video and sound lengths and its pictures', videos' and
  PDFs' thumbnails are made in the background as soon as it is indexed,
  not only once a row is looked at, so a section's time is right sooner
  and rows don't fill in as they scroll. Thumbnails are kept in the data
  folder, so a later start shows them at once. The warming waits while a
  service or Live is on, and what is on screen always goes first.
- Shared UI controls, colour tokens, and modal overlays now live in the
  `lantern-ui` crate: scroll areas keep a permanent scrollbar gutter (no
  horizontal shift when overflow toggles), dropdowns open downward when
  they fit and dismiss on Escape or outside click without mutating rows,
  modal rings block background hover and close when opening Fill,
  clicking `Run` in the mode switch asks twice before starting a service,
  `Escape` cancels any active drag/pull gesture, dropping an audio file
  onto a picture step pairs it as its sound, timeline section segments
  jump to their section on click, and Text (`!t`) prompts to write a
  slide.
- Plan mode says things in words. The plan's title reads "Total 11:48 ·
  Goal 40:00" instead of Σ and ◎, a service's end reads "ends 10:42",
  and being early or late reads "0:45 late". A total that rests on a
  guessed length says so with a "~". Right-click rings name their
  buttons, the Plays options in "This plan" and the rows of Look &
  timing (Picture, Shown with, Sound, Fade in 0.5 s) are labelled, and
  Fill's order and fit choices are words, not symbols.
- An empty plan says how to start: search, drag from the library, or add
  a section, each with its key. An empty library says what a folder is
  for and has a button to Settings.
- "This plan" steps aside while the list of plans is up, its colour boxes
  fit `#000000`, and its lists use the slim scrollbar. A "tight" pace and
  a file that changed are neutral warnings, not on-stage amber. The line
  where Ctrl+Enter adds no longer moves the rows when a search finds
  something, the key-picked row has a focus ring, hints stand off the
  row they describe, and badges on pictures are a little larger.
- Settings: every on/off setting (Blur, Motion, Verse, Keep the screens
  on, the phone remote, streaming outside the plan) is the same switch,
  and the Bible language and how YouTube plays are one segmented pill.
  Each field has its name above it instead of only a placeholder inside
  it, and a section's heading is plain text under the page's pink title.
- The phone remote's source tiles in Live follow the desktop strip's order:
  Bible, your folders, YouTube, Images, Text, Time. Images used to come
  last.
- The phone remote looks like the dashboard and is for Run and Live.
  In Plan mode it says the computer is planning, with the plan's name
  and its start time counting down, and offers nothing to press. In Run
  the stage comes first: a picture of the stage with ● live (or
  blackout), its title, its timeline with play, or its slides as a row
  of numbers, then what is next with its length. Under them sit only
  Prev and a wide Next. The section's pace sits under the strip in its
  tint ("tight", "over"). Swiping up from Next, or tapping the handle
  over it, raises the menu: Blackout and Clear, then the plan with ●
  on stage, ○ next, done steps dimmed and each section's budget or
  pace. Tap a step, then **Show now**. While the stage is blacked out,
  "Blackout on · Lift" over Next lifts it in one tap. The volume moved
  into a panel that drops from the strip's volume pill, with − and +
  in steps of 5% and Mute, and the pill says "muted" in red while it
  is. The page uses Inter, served by Lantern itself.
- Live on the phone starts from sources, not bangs. It opens on a tile
  for the Bible, each library folder under its own name, YouTube, Text,
  Time and Images, under a search of everything, with "Shown this
  session" below to show any of it again. The Bible tile picks a book
  (Old and New Testament grids), a chapter, then a verse, each grid
  sized from the translation; a second verse makes a passage, and its
  words show under the grid before it goes up. A folder lists its files
  in natural order (`004` before `010`) under a search of them; the
  computer does the searching and sends the first 60 that match, so a
  hymnal of hundreds finds hymn 600 by typing `600`. Time
  offers the clock, a timer, the usual countdowns and the next quarter
  hours; Text takes typed lines, a blank line starting a new slide.
  Nothing has a Next button: a tapped result opens **Send to the stage**
  under it, a second tap sends it too, and holding it lines it up on
  the computer instead. ˄ and ˅ beside the small stage card step
  through the slides on stage.
- Plan mode puts the plan in the middle. The library is on the left and
  the preview on the right, on the window's own background; the plan is
  the one brighter surface on it, with no frame, and the strip floats
  over it. With glass on, the plan lets the least of the desktop through.
- The plan has its name large at its top, with its steps, its length,
  its goal and when it starts and ends; under it, the sections as
  coloured bars with their names and lengths.
- Each step in the plan shows its clock time, a picture with its length
  or size in one corner and what it is doing in the other (downloading,
  too small), where it comes from and what it is ("Fixtures ·
  picture"), and its length with whether it goes on by itself or waits.
  The legend under the plan is gone.
- A text step's picture is its first slide drawn small, as the stage
  shows it, in the plan's rows and the search's results; the
  filmstrip under the preview draws each slide so too, its stanza's or
  verse's name on hover.
- The preview's picture or page fills its frame, as a slide or a video
  already did.
- In the library, a picture that would look soft on the screen says so
  with the ⚠ on its picture only, its words on hover; the line under
  its name stays what it is.
- Sections are header rows in every mode, with the section's name in its
  colour, its time against its budget and a line down its steps in its
  colour. What the brackets on the right did is done on the header:
  click to pick, press and move to carry, double-click or ▸ to fold,
  right-click for the ring. The brackets are gone, and so are the
  plan's own bracket, its fold and its ring. In a service a finished
  section folds into its header.
- In Plan mode the strip has the plan's name with its ▾, its settings and
  Save on the left, and Start the service on the right, apart from Plan,
  Run and Live. Blackout shows only in Run and Live. F2 with nothing
  picked opens the plan's settings on its name.
- The library starts with Lantern's own sources (the Bible, YouTube,
  Images, Text, Time, Live, Black screen), each opening the search on
  itself, then your folders. One box at its top finds something to add;
  Look and Check are the two icons beside it.
- The preview shows what is picked with its slides or pages under it,
  and a table of where it is from, how it plays, how it looks and its
  section. Look & timing there holds what the card under a picked step
  held; in a run the card stays under the row.
- `scripts/e2e.sh` runs in a headless sway of its own when sway is
  installed, so nothing shows on the screen, and scripts can point,
  click and drag with a mouse there (`pointer`, `click-at`, `drag-at`,
  `pointer-at-row`). `scripts/e2e/sections.script` goes through what a
  section's header does.
- YouTube is set up in Settings → Library → YouTube. Videos play through
  YouTube's own player by default; yt-dlp, which downloads them ahead but
  goes against YouTube's terms, plays them only when chosen there: "yt-dlp
  first" (YouTube's player when yt-dlp fails) or "YouTube first, then
  yt-dlp" (yt-dlp for a video YouTube won't play outside its site). A
  config that says nothing plays through YouTube's player, so set one of
  those to keep using yt-dlp (`youtube = "yt-dlp-first"`).
- `!yt` searches through the YouTube Data API with a key set in the same
  place (`youtube_api_key`), or through yt-dlp when chosen; with neither
  it says how to set one up. It now finds a yt-dlp.exe beside lantern.exe.
- In Run and Live the strip is part of the same card as the panes, a
  thin line under it short of the card's sides; the cards cast no
  shadow.
- With a plan open, the list of plans opens from the plan's name (▾)
  or Ctrl+O: templates, your plans with their ☆, "New plan" and "Import
  a plan". Nothing of the other plans shows under the open one. With no
  plan open, the list is where Lantern starts, as before.
- The Run pill starts the service, as "Start the service" does.
- A section carried lands beside the section above where it lands;
  over the lower half of a section's header it goes into that section,
  first, and ← and → take it a level out or
  in. Moving sideways no longer changes its level, and it never takes
  in the sections after it. While one is carried, the pane's foot says
  so.
- In Run and Live the dashboard's panes are one card: a thin line
  between two of them, short of the card's top and foot, where there
  were gaps. The line is still pulled to size the panes, and lights as
  it is.
- A step's own sound set to another file (music under a passage, or
  under the last slides of a deck) plays apart from what the step
  shows, so it can go under a video too: the video plays without its
  own sound. It fades in and out with the step, and stops when the step
  is gone back before its slide or something else is put on.
- The other plans, folded under the open one and in the list of plans,
  say what their steps come to beside how many there are. Templates are
  folded under them too, starred: pressed, a new plan starts from one.
- In a service, the tube to what is next fills as far as what is on is
  through: a video or song by its time, slides by the slide, a picture
  by its length. A folded section's tube fills by its steps: each one
  played its whole share (by its time where it has one of its own,
  equal shares for the rest), over every round it comes. Skipping on
  moves it a step at a time.

- A plan is a bracket: the outermost one, round all its steps, with its
  name, its goal, its start and what it comes to beside it. Pressed, its
  card sets its name, goal and start; a right click opens its ring, with
  rename, a copy, delete and the rest of its settings on the left. The
  time row over the plan is gone, and the plan's panel keeps only its
  template, media, Bibles, look, export, copy and delete.
- While planning, the other plans are under the open one, each folded
  into one row as a bracket: its steps gathered into a stacked dot, how
  many and when it was saved, and its name beside its brace. Pressed,
  it opens, and the one that was open folds in with the rest.

- A right click on a step's row, or on a section's bracket, opens its
  ring with what is done to it on the left: rename it, a copy of it, a
  note, take it away. How it flows stays on the right.
- In a service, the plan's rail is the road the service takes. What was
  played, what is on, then what comes in the order it will come: a
  loop's next round is rows of its own, marked "2nd". Between what is on
  and what is next, a tube fills as it nears. A folded section is one
  row with the step of it that is on, and its tube fills with the whole
  section. Unlocked, the rail is the plan again, to change it.
- The + under the plan adds a section, and only that. Live and Black
  screen are always first in the library; pressed, one is added after
  the selected step. A note is made from a step's ring, not as a step.
- In a service, the top bar holds it against the goal of where it is:
  the innermost section under way that has a time, else the plan's.
  Its name, how long so far against the goal, and a thin bar under
  them, red once over.

- A double-click on a folded section's bracket opens it again, as a
  double-click folded it.
- In a service, the road moves as the service goes on: the ring of
  what went on opens and what was on fades to played, rows grow and
  shrink to their new heights instead of jumping, the tube to what is
  next fills smoothly, and a loop going round sends a light back up its
  bracket. With motion off, all of it is where it ends up at once.
- In a service, the road lays out a loop's round under way and the
  next, no more: the rounds after are one row, "again ×3", "again
  until 10:30" or "again, for ever". A loop for ever no longer fills
  the rail with sixty rows, and what comes after a loop until a time
  is still in sight.
- The session can say the road ahead: every step still to come, in the
  order the service will reach it, which round it comes in, when, and
  whether it waits for the operator. Nothing shows it yet; Run's line
  will.
- In a service, a section that is over can be opened again: press its
  folded row to see what was played, and double-click its bracket to
  fold it back. Double-clicking a bracket in a service no longer takes
  that section live.
- Live and Black screen in the library can be dragged into the plan like
  its files: the same place opens where they would land, and letting go
  puts the step there. A press without moving still adds it after the
  selected step.
- A joined line runs into a folded section's stacked dot when the step
  it goes on to is folded away, as a loop over it does; and out of it,
  down to what follows, when the section's last step goes on by itself.
- The old heading row is gone. A section that holds only folded
  sections is a bracket round their rows too, and a loop over it runs
  beside the folded rows instead of disappearing.
- Under the pointer, a bracket lights up: the rows it holds, folded
  rows too, take its colour, it is drawn thicker, and the other brackets
  fade; the sections inside it keep their own colours, a lighter shade
  over their rows. The plan's bracket does the same, lightly over every
  row. The lanes beside the rows make room for the pointer: coming from
  the rows, the innermost bracket comes to meet it; coming from the edge,
  the outermost comes forward and the rest step back, sliding, while the
  rows keep their width. Carrying a step or a section, the bracket it
  would go into lights up the same way and its lane widens; this takes
  the place of the line down the side of its rows. The thin colour mark
  on each row is gone.
- A section's ring is in its bracket's colour: what is lit on it, and
  its name on the card under it.
- The plan's bracket does what a section's does: pressed, the plan is
  picked (F2 renames it, Ctrl+D copies it, Delete twice deletes it, Esc
  lets go); pressed twice, the plan folds into one row like the others
  under it, and opens again the same way; a right click opens its ring.
- A section's bracket is square, and in a colour of its own, from six
  that read on dark and on light themes. Its folded row, its brackets
  on the Run rail and the top bar's goal take it too. A
  section takes the next colour its neighbours don't have; its ring has
  a swatch that fans out the six to pick another. Where the brackets'
  names leave the steps too little room, the names fold away and only
  the coloured brackets stay; a bracket's name and what it takes come
  up under the pointer.
- The plan's card is its ring too: its head or its brace pressed, or
  a right click, opens the ring with the card under it (its name,
  goal, start, what it takes, how it moves). The ring opens like
  bubbles: its buttons pop out one after another, past their place
  and back, and the card rises in last.
- A section's card is its ring now: a right click on its bracket opens
  the ring with the card under it, its name (renamed there), the time it
  is given, the time of day it should be over by, and what it takes.
  Fill is a button of the ring. Picking a bracket no longer opens a card
  over the steps, and its name and times stay written.
- A step cut off at a time of day starts fading early, so it is silent
  when the time comes, and a picture that goes on by itself fades out
  within its own time: a fade never adds time.
- The service's time, its section and the clock in the top bar keep
  their width as they count, so nothing beside them moves.
- Folding a section closes its rows up into its one row, and opening it
  grows them out again, with no old heading row showing on the way.
- A folded section, or one that is over in a service, stays a bracket one
  row tall: its steps gathered into a stacked dot with how many there are,
  beside it its name and, when over, how long it took against its time
  (red when over it). The old heading row and the pause marks between
  folded sections are gone.
- **Steps that go on by themselves are a join**, part of the plan's one
  flow as a loop or a drawn order is: the line down the dots from one
  step into the next. Carrying keeps to it as to a loop. A step carried
  out of a join, or out of a section whose steps all go straight on, is
  refused and the join's line turns red; Ctrl cuts it loose, and the
  steps either side of it go on into one another; Alt strips it. Steps
  carried in between two joined steps are joined too. A join may lie
  across a loop, a drawn order or a heading. Making one step wait parts
  the join there. A section's "every step goes straight on" is its own
  join now, and turned off it no longer makes steps wait that the plan
  or a join has go on. Plans saved before go on by themselves where
  they did.
- A section carried over steps lands among them, before or after the step
  under the pointer: it goes into the section that holds them and holds
  only its own steps, and those after it stay where they were.
- A section that is carried is shown as letting go would have it: the
  section it would go into slides out a lane and takes its place in.
  Brackets slide to where they go instead of jumping.
- A section with nothing in it is a bracket too: beside a dashed place
  where its steps will be, with its name and the time it is given. A
  press on the place picks it, and steps carried over it land in it.
- The places of carried steps show every flow the steps have among
  themselves: the line from one that goes on into the next, as well as a
  loop or a drawn order they bring whole; and none of them while Alt is
  held, which strips them. The card at the pointer has a mark for joined
  steps too.
- The place that opens for what is carried is in its shape. For steps, a
  dashed place for each, with its dot's place on the line; the section
  they would be in takes them in, and a loop or a drawn order they bring
  whole is drawn beside them. For a section, one place with a dashed
  bracket and its name. The card at the pointer has a bracket for a
  section, and a loop's or an order's mark for steps that bring one.
- A loop is worked on along its own line, as a drawn order is: pressed
  and pulled along, that part of it is rubbed out, and what is left
  either side still comes again; pressed twice, all of it goes. A loop
  pulled over a part of another becomes one loop with it. A line pressed
  once picks the steps it holds, to be carried together.
- What can't be shakes and flashes where it is: the line that was pulled,
  not only the words that say why. A line to a step that is aside leans
  to it, like a thread.
- A picked section's card is beside its bracket and covers no step: its
  name, the time it is given, the time it takes, and filling, renaming
  and taking it out.
- The clocks that count keep their width, so what is beside them stays
  still.
- Steps are picked together: Ctrl and a click adds one or drops it, Shift
  and a click takes all from the selected step to there. A mark beside
  the last of them makes a section of them, and asks its name. Held and
  moved, one of them carries them all.
- Carried steps keep to the flows they are in. Where letting go would cut
  a loop or a drawn order, the card beside the pointer says so and names
  the keys that allow it; let go there, nothing moves, and the steps and
  the line that would have been cut shake and flash. With Ctrl they are
  cut loose from it and keep what is among themselves; with Alt they lose
  every flow. A loop's line held and moved carries all it holds.
- A section that holds others writes its name beside its own steps, in
  the room the innermost brackets use, so each one further out costs only
  the width of a brace.
- The plan can now hold what brackets need, ahead of the plan pane
  showing it: a section with an end of its own, so one can stop while the
  one around it goes on; a time of day a section should be over by, with
  when it is expected to end; a section made over steps that are there,
  and unmade leaving them; and steps carried together, refused where that
  would cut a loop or a drawn order unless they are cut loose or stripped
  of their flows. Filling a section with an end of its own puts the steps
  in it.
- A section is a bracket to the right of the steps it holds, with its
  name, the time it is given and the time it takes beside it; sections
  one in another are brackets side by side. It has no row of its own
  while it has steps in sight: one folded away or with nothing in it yet
  keeps its row. A press on a bracket picks the section, and a card over
  its name says what it is set to and what can be done to it; held and
  moved it carries the section with all it holds; pressed twice it folds;
  a right click opens its ring.
- A drawn order is worked on by hand along its own line: pressed and
  pulled along inside it, that part is rubbed out; pulled from a step it
  shares with one, the two become one; a double click on its line takes
  all of it away. Two that only touch stay two, each drawn by itself.
- A pull that can't be says why beside the pointer, with a warning mark:
  too few steps, a drawn order across a heading, or a span that would cut
  another in two. Letting go says the same.
- A plan is one flow: one line runs through every step, straight past
  the headings, and a section is only a name for a part of it, with its
  time and an arrow that folds it. A loop or a drawn order is a span laid
  over the steps, from one to another or over all a section holds, and a
  loop can run across headings. Spans sit in lanes beside the line, each
  further out the more it holds. Plans saved before are read as they
  were: a section that came again becomes a span over that section.
- What can't be is refused where it is pulled, in the colour of what is
  wrong: a drawn order across a heading, and a span that would cut
  through another.
- In a service, a loop says which time round it is (1/2), the step that
  is next is marked wherever the flow goes, and where the flow goes back
  when the step that is on ends, what has played is shown along the
  loop's line.
- Each level of the plan has its own line. A section's runs down from
  its dot: on to the next section's dot where it hands over by itself,
  and curling back from the level of its last step where it comes again.
  Its steps sit further in, with the line of a loop round some of them
  between the two.
- What is drawn for a section's steps (their joins, their loops, their
  drawn order) steps back until the section is worked on: the pointer is
  on its steps, one of them is selected or on, or a dot is pulled there.
- The line down the plan's steps is one drawing over the whole list,
  made from where the rows really are: a line is as long as the way
  between its two dots, what has played is that share of it, and what a
  loop says of itself is at the middle of its line. Before, each row drew
  its own pieces and they were made to meet.
- It moves: what has played catches up after a jump, the ring of the step
  that goes on opens out of its dot, a line that is joined, a loop or a
  drawn order is drawn in from its start, and the dot under the pointer
  shows it. With motion off, none of it moves.
- The line of the step that is playing is hollow where it has not played
  yet and solid where it has: how far it has come is plain.

### Removed

- The buttons that took a section in or out a level. Dragging it still
  does, and so do the keys.

### Fixed

- Opening or creating a plan during a no-plan show now ends the old show so the
  opened plan plays and "Keep as a plan" saves its steps to disk.
- The phone remote now displays 1-based slide numbers and binds loopback only
  during isolated runs; remote restarts no longer stall the stage.
- Space or PgDn soon after a PDF or presentation goes on turns to its page
  2, as it does once its pages show. While Lantern was still making the
  pages, it took the file for a single page: it went on to the plan's next
  step, skipping them, or, for one shown off the plan, back to the plan.
  A step that goes on by itself still goes on when its time is up or its
  sound ends: it turns no page of a file whose pages are still being made.
- Ctrl+Z and Ctrl+Shift+Z no longer reach the plan, or the projector,
  while the operator is typing in the search or in the library's find
  box. They took back (or did again) the plan's last edit, and in a show
  put back what was on the projector before the last thing shown, while
  the operator was only typing. Neither box has an undo of its own, so
  while what the operator typed is in one they now do nothing, even after
  a clicker press or Undo take, and while the search box holds them the
  Undo take button, the ↶ ↷ hints, a removed step's undo hint and Clear
  the stage's hint don't offer them. In the search box they act again
  once it is empty, right after Enter, Show now or a double click shows
  something (the next letter then starts a new search), or once the plan
  starts playing, and a live slot's own search doesn't hold them until
  the operator types in it; in the find box, once it is empty or the
  caret leaves it. The rule is the key's: whatever is moved onto Ctrl+Z,
  Ctrl+Shift+Z, Ctrl+A, C, X or V waits the same way, undo moved to
  another key doesn't wait, and Settings says which keys wait, and in
  which box.
- In a show, a step clicked to look at stays in the preview as the plan
  goes on (Space, PgDn, PgUp, the clicker, the phone, a detour and the
  way back): pressing on no longer throws away what you went to look at.
  Enter or **Show now** still puts it on as the plan's step. It lets go,
  and the preview shows Up next again, once the plan reaches it or goes
  past it, once something else is lined up in its place, on Esc with the
  search box empty, and on a second click on its row. A step that shows
  nothing (a live slot, a black screen), looked at, is labelled "looked
  at", not "next press".
- In a show unlocked for a change, a step's name being typed closes when
  the plan locks again as the show moves on. Its field stayed open and
  kept the keys, so → and Ctrl+Z did nothing until Enter or Esc closed
  it. What was typed is kept, and the step is let go, so the Enter meant
  for its name puts nothing on.
- In a show, Space goes on after the Esc that closes the search, as the
  preview says. Esc gives the search box the keyboard for the next
  search, and Space typed a space into it instead. Now a Space typed into
  the closed search's empty box is the press, once however long it is
  held, and letters still start a search. With the plan unlocked for a
  change, Space there still types.
- Lantern no longer comes back in an older service in place of one a
  newer Lantern kept. It can't read the newer one, and took it for no
  service at all, so after a crash in a newer Lantern an older one picked
  up the service before it. Now it picks up none, and its log says why. A
  service whose plan is in a newer format, or that a newer Lantern changed
  during the service, counts as a newer Lantern's too: one it changed was
  picked up as it was before the changes.

- After a crash, Lantern picks a service up at its last press even when
  the last line of the service's log lost only its newline. That line was
  taken for one cut off partway and cut away from the log, so the service
  came back one press early and the press was gone for good.
- The stage left up after a service is treated as in front of the room
  until you close it: one stray close of the dashboard no longer quits and
  drops the projector to the desktop (it asks again), one stray F7 no
  longer closes it (the second press does, as in a show), and the screens
  are kept on so they don't blank or lock over the stage. A stage open while
  planning that no show has used, as a preferred screen opens it, no
  longer holds notifications or runs the start command all session. The
  start and end commands run one after the other, so closing and reopening
  the stage quickly can't leave notifications paused or let go wrongly.

- A PDF or a presentation turns its pages on the projector without black
  between them: the page turned to was read from its file only as it was
  drawn, which left the stage black for up to half a second at each turn,
  going into a PDF or out of it, and longer when paging quickly. Now the
  page on stage and those either side of it are made ready ahead, as is
  the first page of a PDF or presentation coming up next, and the stage
  shows what was on until the next page is ready. A big picture cut to no
  longer flashes black for a frame or two either.

- Paging through a PDF or presentation, or going into one, no longer
  freezes Lantern for up to half a second: each page was put on the
  graphics card on the app's own thread. The first time a PDF is shown
  after a video, its page comes up as quickly as before again: it was
  read twice at once.

- A loop of two steps goes when one of them is removed, or moved away with
  a section, as it does when that step is moved out of it: the other step
  no longer comes again on its own. A join of two steps goes the same
  way, and so does a loop over a file's pages when the file is cut down
  to one page. Dragging a section so that a loop or join would be left
  round one step now turns red, as the drag means to, and a section or
  step moved so that a loop's steps still lie together keeps the loop.
- A text slide keeps what Lantern knows about it when its words are
  edited: fixing a typo with "edit text" no longer makes it a different
  slide that was never used. A text's id is now short and no longer its
  words; plans saved before still open. The record of what was used
  (`usage` in the data folder) is now one JSON object a line, so no id can
  break it: the old file, whose text ids ran over several lines and read
  back wrong, is read with those records put back together and written
  again the new way (an older Lantern reads that file as no usage at all).
  Editing the words of a text that is on stage still shows "The plan is
  waiting" until it is shown again with the new words.
- Saving as you edit, followed up: a plan saved before it had a name
  (`untitled.json`) takes its name in its file once named; a plan's file
  changed or deleted outside Lantern is no longer overwritten by itself
  (the reason shows, and Save or Try again replaces it); Ctrl+S's tick
  shows only when the plan was saved; Make a copy while the name is being
  typed names the original, and the copy “<name> copy”; and a save waits
  for its moment without waking the app every 200 ms.
- The projector never shows the mouse pointer or the desktop: the pointer
  is hidden over the stage window, and ending the service (or leaving
  Live) leaves the stage open and empty until you close it with F7 or
  the stage button, or quit. Notifications are held while the stage is
  open, not only during a service; the start and end commands under
  Settings → Service run as showing starts and ends.
- Blind-usability fixes across planning, search, Run and Live: opening or
  focusing search closes any open inline edit so `Down`, `Ctrl+Enter`,
  dragging and `Escape` work immediately; `Add to the plan` stays enabled
  whenever `Ctrl+Enter` would add a result; `Time` (`!t`) no longer shows
  `Text` (`!x`) slide copy; selecting a Text slide or Countdown renders in
  Plan's `PREVIEW` pane; multi-slide text steps take their title from the
  first slide; `Run` disarms when switching to `Live` and disables with a
  clear tooltip there; `Live` shows an empty-state hint; `Begin` stays
  reachable when previewing a step before starting; Settings dropdown
  chevrons use glyphs present in bundled Inter; inspector scrollbars keep
  their gutter and bottom padding; `1 of 3`, step hover actions, `Make a
  copy`, `Unlock to edit` and pill labels stay on one line; `Run` preview
  corners stay inside their rounded ring; `Rehearse` has its own row; the
  text-slide editor uses the rounded input border; adding a multi-slide step
  from search shows its filmstrip immediately; on Hyprland `lantern-stage`
  opens directly onto its target monitor instead of flashing fullscreen over
  the dashboard; and the library shelf distinguishes `OPEN A SEARCH` chips
  and click-only `✎ Text slide…` from draggable chips.
- A planned sound that plays over the picture an earlier step left no
  longer shows as "live · off the plan" with "The plan is waiting" in a
  run: it is its step, as it is after a video.
- The preview follows the selected step however it changes: a text slide
  just added is what the preview shows, and a step that is removed, or
  undone away, takes its preview with it, so no "Show now" or "Add" is left
  for a step that is gone and a run's "Next step" comes back.
- A stage window closed while it was still opening (a quick switch in and
  out of Live) is closed once it appears, and shows black until then. It
  used to stay open on the audience's screen, showing the whole dashboard.
- Keys no longer reach what an open window hides. With the settings open,
  the arrows, Delete, Ctrl+Z, Ctrl+N, Ctrl+D, Alt+arrows and typing leave
  the plan, the library and the search alone; with a step's ring open,
  so do Delete, Ctrl+Z, Alt+arrows, PgDn and typing. Blackout, clear,
  pause and the stage window still work. Escape closes only what is on
  top: a menu, then a ring, then a name being typed, then the search. An
  Escape that closes a menu in the settings no longer also asks about
  unsaved changes or closes them. Right-clicking a section's header
  selects it, as right-clicking a step's dot does.
- A video or sound file changed on disk is measured again. Its length
  stayed a guess ("~4:00") until Lantern was started again.
- Something dragged from the library lands wherever it is let go in the
  plan: under the last row and under "+ Add a section" (the end of the
  plan), in a plan with nothing in it (its first step), and on the place
  of a section that holds nothing (in that section, even one that was
  ended by hand). Before, it landed only once the pointer had come onto
  a row, so those drops did nothing. A plan row dragged under the last
  row lands at the end as well.
- Black screen, Live and Section in the library are dragged or clicked,
  never both: pulled a few pixels they are carried, and letting go adds
  nothing more, even back on their own row; let go where they were
  pressed they are added as before. A file's row pulled and let go on
  itself is not picked either.
- While something is dragged over the plan, the rows under it stay as
  they are: the selected step no longer swaps its length for its buttons
  as the pointer crosses it, and a section's fold arrow no longer comes
  and goes.
- A new section's name can be typed as soon as it is added, and F2
  renames the selected section: its name turns into a field on its
  heading, as a step's does in its row. Before, the typing went to the
  search box. A double click on a section's heading now renames it
  (in a service it still folds it); its arrow folds and opens it.
- A section's right-click ring says all nine of its names on one line
  each, none over another: a name is as wide as its words, "Rename" sits
  over its button, and the colour swatch moved clear of it. A name that
  would cover a button, such as a colour fanned out, isn't shown.
- A loop over steps inside a section now counts in the section's header
  time, its end time, and the service end, not only in the plan's total.
- Naming a new plan returns to the library on Enter or Escape instead of
  leaving This plan covering the library, Look has its own palette icon
  on named lens tabs separate from the find box, Brave is labeled "Web
  images" with a globe icon, SEARCH and ADD A STEP are compact filtered
  chip groups so YOUR FOLDERS stays above the fold, opening search keeps
  the plan readable, and hovering a step no longer hides its title behind
  seven buttons.
- "Make a copy" in This plan has room either side of its words. Opening
  Your plans puts This plan away, so closing the list no longer pops it
  back open, and the phone remote shows a section's time as the exact
  "4:00", not "~4:00".
- Searching during a service no longer shrinks the live picture or hides
  Up next: the search opens over the plan. A new search drops the last
  pick's preview, so "Nothing found" never leaves a Show now button
  under it, and closing the search brings Up next back. "Next step" is
  the one solid button of a service, large, at the foot of its pane;
  Save is a small icon; the live video has no "video" label over it;
  and no lines divide the panes. The service's times say what they are
  ("Elapsed", "Goal" or "Planned", "Ahead" or "Behind", "Ends") instead
  of signs, the list of sources leads with each source's name with its
  `!b` beside it, and a Run button that can't start says to add a step.
- Closing the stage window during a service or in Live takes a second
  press: the first turns its button red with "Again to close", and it
  forgets after a few seconds. While the stage window is closed, the
  picture of what is on stage loses its amber ring and is dimmed, so it
  never looks live. While planning, it still closes on one press.
- The top strip no longer cuts words or the time in half on a narrow
  window. The time of day has its own place at the right and always
  shows during a service; when room runs short the sources' buttons go
  first, then how far ahead or behind, then the section, each whole.
  Blackout is as wide on as off, so the buttons beside it stay put, a
  lone source button no longer shows by itself, and "1 problem" shows
  once, under the plan, instead of also in the strip.
- Blackout and on stage no longer look alike in any theme. Blackout and
  failures are always red and what is on stage always amber, whatever
  the `colors` file says, and a section never takes a colour that looks
  like either one or like the theme's own colour. Live mode lights the
  mode switch in the theme's colour, not blackout's red. Buttons, fields
  and sliders have edges you can see, scrollbars are slim and sit on the
  pane's edge, and every length reads as a clock, with `~` before a
  guess: `~4:00`, not `~4 min`.
- The phone remote is easier to use: its buttons, plan rows and sliders
  are at least 44 px to touch, the page can be pinch-zoomed, and when
  the connection to the computer drops the strip says "Reconnecting…"
  in words instead of only showing a small red dot.
- The ready check doesn't wait on YouTube downloads when videos play in
  YouTube's player, and only downloads ahead with "yt-dlp first"; a
  failed download there says YouTube's player plays it instead.
- The end-to-end screenshots work again while planning, when the stage
  window is closed: those shots are of the dashboard alone.
- The Windows download now says what of it is others' software, under
  which licence (GStreamer is LGPL, poppler GPL) and where to get its
  source: THIRD-PARTY-NOTICES.txt, with the licences in licenses\. The
  Linux download now carries Inter's licence, as the font is built in.
- The README says what is up to whoever runs lantern: the right to show
  songs, videos and pictures to an audience, and YouTube's and Brave's
  terms for what comes from them.
- A section that holds only other sections, in a plan pane with no room
  right of its bracket, wrote no name at all. It now writes its name up
  its bracket, with its total where that fits, and a long name cut short.
- A section carried over an empty section goes into it, as over its
  bracket; its place lights where it would land. A bracket's head and
  foot, pulled to stretch it, are thin bands at its ends, so a
  one-step section is picked up by its bracket and name; and pulling a
  head no longer changes the sections' colours.
- A section whose steps are all being carried keeps its bracket and
  its empty place, instead of vanishing. Carried over an empty section,
  its own place lights in its colour as where it lands, with no second
  gap, so it no longer looks as if that section swallows the next.
- The end of a join carried to beside its other end (into an empty
  section between them) is no longer refused: the join holds the same
  steps and stays.
- A refusal shakes what it is about: the picked step when its card
  refuses, nothing left over from an earlier refused carry.
- A ring's buttons no longer overlap (those on its left were too close
  together), and a ring opened near the window's edge or the strip moves
  in so all of it is in sight.
- A wide plan pane no longer pushes the strip's last buttons (settings
  among them) off its right end: those have their room first, and the
  modes, which start over the stage's pane where there is room, move in
  when there isn't.
- The plan pane no longer keeps an empty strip right of the plan's
  bracket: the plan writes its name at its head, so the rows get that
  room for their names.
- A step showing another picture in place of its own, or the picture
  kept from before, no longer reads as off the plan on the dashboard
  ("live · off the plan", "The plan is waiting"). A sound playing apart
  that didn't say its length as it started says it once it knows.

- A presentation's or a PDF's step shows its first page in the preview
  and Up next, not a blank card that says "loading…".
- Rows taken away, or folded into their section, close up from as tall
  as they were drawn, so a picked row with its card no longer jumps.
- What a fill proposes stays as the library goes on being measured:
  only the room it leaves is filled from what was just measured.
- A section carried in amongst the steps of a loop, a drawn order or a
  join is refused, as steps are, instead of quietly taking it away. Its
  card says so before it is let go.
- Moving or making a section no longer changes the other sections'
  colours: each keeps the one it was shown in. The card of a carried
  section is square-bracketed too.
- In a wide plan pane, the name of a section that holds only sections is
  no longer written over the bracket of the one outside it.
- A step's ✕ under the pointer takes its length's place, so in a narrow
  plan pane its name is no longer cut down to nothing.
- The mark that makes a section of picked steps is square, `[+]`, as
  the brackets are now, and it sits under the last picked step's name
  instead of cutting it off in a narrow plan pane.
- A fill's buttons sit above what it proposes, so they stay put while
  more of the library is measured and the proposals change.
- Accepting a fill with its ✓ did nothing: since a press on nothing
  closes the fill, the press on its buttons counted as one. Opening a fill
  also closes its section's card, which lay over what it proposes.
- Steps carried into an empty section: its bracket takes in the place
  opened for them, as the result will be. A bracket's name is no longer
  placed by steps that are being carried (it jumped over another's).
- The buttons for steps picked together sit at the end of the last of
  them, in place of its time, not over its name.
- A section's loop or drawn order picked by its line carries the section
  when one of its steps is dragged, rather than nothing moving.
- A press on nothing in the plan closes the kinds of step to add and the
  fill, as it closes a note.
- Brackets picked with Ctrl (on their name too, not only their line) are
  taken in whole when a section is made of them; its `{ + }` sits by the
  last of them.
- Three levels of brackets in a narrow pane no longer squeeze the step
  names away: a section that holds only sections is then its brace alone,
  its name in its card. The open section card is narrower.
- A note on a section shows in a service only with the first of its
  steps to come, and in Up next just before it, not under every step.
- In a service the step that is on keeps its whole name: how far it
  is goes under the name, and its note marks come off its row (its notes
  are open under it).
- A step a shuffle has given already this round shows as played, though
  it stands after the one that is on.
- A section's card says how late it would end in minutes ("ends 11:35,
  5 min late"), and fits the pane again with its − and +.
- A file carried in from the library made the list jump: the place that
  opened for it moved the row it was over from under the pointer, which
  forgot where it would land, closed the place, and so on. It keeps the
  last row it was over now, and its place is a step's, taken in by the
  section it would land in.
- Carrying a file in from the library, or a section by its bracket, made
  the rows jump about: with the pointer in the room of a step's brackets,
  where it would land flipped between that row and the start of the
  section. It goes by the row everywhere now.
- A section that holds only sections is a bracket round them, not a
  heading row.
- A right click on the line of a section that comes again opens how
  often it does, anywhere along the line: as on the line of a loop round
  some steps.
- The line under the step that is on looked half filled before anything
  had played: it was drawn in a faint stage colour until the stage had
  the step. It is the plan's colour until then.
- A video whose pixels are not square (the hymn videos are) played with
  the sound breaking up on a busy machine: every picture was worked over
  again to square them, which cost more than decoding it. It is stretched
  as it is drawn instead; a hymn takes a third of the processor it did.
- A pull from a step's dot says which line it draws by the way it goes,
  and can change as it goes: to the left a loop, to the right a drawn
  order, straight up a loop and straight down a join. The right side of
  the dots is no longer a place of its own to press.
- A line's mark is at the middle of the whole line, between two steps
  where that is its middle. It sat in the middle of one row, off centre
  and cutting a short line in two.
- In a service, what is still to come of the playing step's line is a
  line to be filled, not a gap: it was drawn so faint that the fill
  looked broken.
- While planning, the room either side of the dots is always there, so
  rows don't shift as a pull begins.
- What you usually use is taken from what you picked yourself: looked
  up and shown, or put in the plan from a search or the library. A step
  that autofill put in the plan no longer counts when it is shown, so
  filling with whatever fits does not teach Lantern that you like it.
  Replacing such a step with something you picked makes it count again.
- In the ring, a time to come again until is a pill that grows into a
  small card once a time is set, with how it ends and what that comes to
  inside it: they were a row of their own under all three choices. A thin
  line joins the repeat button to its choices.
- Under an open ring, what is written and drawn goes dim and every
  ground stays as it was, so the ring is what is read. It laid a dark
  sheet over the whole window.
- A service with a video playing does less work: the curl and the other
  drawings are kept from frame to frame instead of worked out for each,
  and a pointer moving over the plan no longer draws the whole dashboard
  again at every move (it did, so a right click knew where to open).
- In a service, the step that is on fills the line from its dot to the
  next step's as it plays, in place of the bar under its row, and the
  ring round its dot is centred on the rail.
- Scripts: `mode start` and the like were refused as taking no argument.
  `loop N M` and `loop N M until 10:30` draw a loop.
- The curl beside steps that come again is one even dashed line: its
  pieces were pictures stretched to each row, so the dashes changed size
  and broke where rows met, and the arrow at its head was ragged.
- The ring dims what is under it, so its buttons read; they sat straight
  on the steps' names. The minus, the number, the plus and the ∞ sit in
  the middle of their pills.
- The line down the plan's dots is unbroken from one step to the next: it
  stopped short at each row's edge. A step's dot is pressed like the line
  under it, to join the step to the next or part them; before, only the
  line was, and a click on the dot did nothing.
- A long plan name is cut at its edge instead of drawn over the step count.
- Enter on a search that found nothing no longer shows what was looked at
  before, or jumps the plan to the selected step.
- Typing after showing a search result starts a new search instead of
  adding to the old one.
- A step's name or length field kept only the first letter typed after a
  save or open; the rest went to the search box.
- A length or time field takes only digits and a colon; letters stayed in
  it unread.
- Text over the stage's image was hard to read: the image is now dimmed
  under text (**Dim image** in Settings, `dim` in `[stage]`, 60% unless
  set).
- A video, picture or PDF page that doesn't fill the screen has plain bars
  in the background colour beside it, not strips of the stage's image.
- With nothing on stage, On stage shows the stage's image as the projector
  does, instead of "Nothing on the projector"; and blackout is black then
  too, where it showed the image.
- On stage, Up next and Preview show a video's still instead of a black
  box that says "video".
- Passages in the results all had the same unreadable thumbnail; each now
  has a book and says how it starts.
- "Next step · PgDn" was cut off at the bottom of a 720-line window with a
  video on stage: the monitors now shrink to leave the buttons room.
- A title too long for its place ends in "…" instead of being chopped
  mid-letter or running off the pane.
- In a window narrower than about 1140 points the plan and stage panes
  narrow, down to 330 and 280, so the search and results keep some room;
  the bang rows no longer draw over themselves.
- A step's name and a folder's or Bible's path have a line to themselves:
  they showed about twenty characters.
- The plan's rows no longer move when "Saved…" or the readiness chip comes
  and goes (they're under the list now), or when a step goes on stage.
- The circle in the plan's header says "Look"; tooltips are solid, and
  the star's no longer covers the Edit button.
- The plans list counted section headings as steps, so it said "6 steps"
  for a plan whose header says "4 steps".
- PgDn lets go of the selected step, so while the plan runs only the step
  on stage is lit; the pink line then shows where Ctrl+A adds (after the
  current step). Looking at a step of the plan, the button says "Add again".
- Live slot, Black and Note rows have a picture like the others (an icon,
  or black), no longer repeat their name underneath ("Note / note"), and
  their empty length box says "min".
- The plan pane says "Saved “Domingo”" instead of the file's name, and the
  plans list no longer shows its folder's full path.
- Ctrl+N, or opening another plan, asks first while the plan is running;
  one key mid-service took the plan away.
- The Next button says "Next slide · PgDn" while PgDn steps through what's
  on stage, and works then even at the end of the plan.
- With something shown on the fly in the middle of the plan, On stage says
  "off the plan", the step says it's waiting, and **Back to the plan**
  shows it again.
- Downloaded videos no longer say "ready" on every row and caption; only
  queued, downloading and failed are said.
- "Ctrl+A adds the result here" shows only while a search has a result to
  add (the pink line stays), and the line of keys under the results only
  with the search empty before the plan runs.
- The plans list's headings no longer have a line of instructions under
  them.
- The home screen (the middle, with the search closed) leads with a search
  box to click and sets the keys in three columns, where it had one long
  column and a scrollbar in the middle of the pane.
- Importing a plan when one of the same name is already saved names the
  new one apart ("Domingo (imported)"), and says it's the imported one
  that opened. They were two rows that read the same.
- Opening another plan (or deleting the open one) no longer changes the
  font and colours of what's on stage. It keeps the look it went up with;
  the new plan's look starts with the next thing shown.
- Ctrl+A in the search box only selects what's typed. It also added the
  result to the plan, unnoticed. Adding is now Ctrl+Enter, and standby
  Alt+Enter; both can be changed under Keys.
- "Behind" and "ends in" count the section under way for its whole
  time, as they do the ones to come. A service that started late read as
  ahead while its section had time to spare.
- **Up next** says "No plan open" or "This plan has no steps yet" when
  that's why nothing is next. It said "The end of the plan" either way.
- A folder that isn't on this computer says so under its row in
  Settings, for the plan's own and the library's, and the save notice
  names it. It was saved without a word and never searched.
- Settings keep what's on stage in sight: while something is live, their
  header shows its state, its name and a small picture of it. They cover
  the stage pane, which left the operator blind mid-service.
- Settings say when they have unsaved changes, and Esc asks once before
  discarding them: the first press says so, the second closes. Esc
  dropped them without a word.
- Two actions on one key show at once under Keys, in red on both rows
  with the other's name. Only Save said so. ↺ says which key it puts back.
- The Blackout button is solid red while the projector is black and says
  "Blackout is ON: end it". On and off looked almost the same.
- **Its Bibles** says in words what the plan searches ("Searching only
  RV1909"), and with a single Bible says so in place of a toggle that
  changed nothing. It names a Bible the plan asks for that isn't here.
- An example in an empty field is dimmer and starts with "e.g.", so it
  isn't taken for a value. The import field's line reads "Or type where
  the file is".
- Ctrl+Z right after deleting a plan brings it back, and the notice says
  so. It did nothing.
- The line under the plan (an export's result, an error) wraps where it
  was cut off, and a selected step's length looks like the button it is.
- In a narrow plan pane a section keeps its name, and its time is what
  gets shorter ("8 min / 15 min") or cut. The name was cut first.
- The search drops from the strip as one body with it: the same colour, no
  line where they meet, and curved shoulders into the strip. It's as tall
  as what it holds, and its list scrolls once it reaches the window's foot.
  It was a full-height box of another colour.
- Esc empties the search and keeps its bang chip, so the next search asks
  the same source: several verses or videos in a row. Esc on an empty box
  closes the search; Backspace there still takes the chip away.
- The strip and the search that drops from it are the cards' colour; a
  shadow sets the dropped search off from the card under it.
- A YouTube video with surround sound plays straight from YouTube like any
  other, with its stereo track; it used to fail to start and be downloaded
  instead. A stream on a slow network gets twenty seconds to start, not
  five, before Lantern falls back to downloading it.
- A video that stops on an error says so. A stream whose network went away
  used to look like a video that had reached its end, and a step set to go
  on by itself moved on; now the stage reports it failed, with the reason,
  and the plan stays where it is.
- The time under a video stays where you dragged it while the video gets
  there. It used to fall to 0:00 until the picture came back, which on a
  stream is several seconds.
- Jumping around in a video streamed from YouTube is quick: about a second
  for a short jump and a few for a long one, where a jump of some minutes
  took up to twenty. Lantern now reads the stream in pieces, the way
  `yt-dlp` downloads, which YouTube doesn't slow down.
- A video YouTube refuses for its first moments still plays straight from
  YouTube. About half the time a stream's address is refused for a second
  or two after it is issued; Lantern used to give up at once and download
  the video instead, and now asks again for up to ten seconds. When a
  stream can't start, the log says what YouTube answered.
- A video streamed from YouTube is heard. The sound server remembers when
  Lantern's sound was last muted, which a video loading ahead does to
  itself, and a stream could start under that mute and play in silence.
- A jump in a long video streamed from YouTube lands in a second or two.
  An hour's jump in a two-hour video left the picture still for over a
  minute, long enough to look frozen. The stream's files each begin with
  an index, and Lantern now plays them in a way that uses it. A stream
  whose network goes away is still reported as failed, not ended.
- Going down a list of YouTube results no longer asks YouTube for every
  result on the way. A result has to stay lined up for a moment before
  Lantern fetches it; each one passed used to start a `yt-dlp` of several
  seconds that nothing stopped.
- The phone remote answers a browser that connects first and asks later.
  Phone browsers open connections ahead of time; Lantern closed one that
  waited ten seconds, and the browser gave up on the page ("too many
  retries"). Settings › Phone now also says whether a phone has reached
  the computer, which tells a problem of the network's from one of
  Lantern's.
- The phone remote's address and code follow the network. After the
  computer joined another Wi-Fi or a hotspot, Settings › Phone went on
  showing the address it had when the remote started.
- A video taken while it was still loading starts by itself: double-clicking
  a file showed it held at 0:00 until it was paused and played again.
- A number finds the file numbered so: `4` finds `004.mp4` first, then
  `040`, `041`, `400`, where it used to list `400` to `499` and never
  `004`. Results that match equally come in number order, not `1, 10,
  100, 2`.
- While a slide's video plays, the Next button says what it does, **Next
  slide** or **Back to slide N** after the deck's last slide, where it read
  "Next step" and looked switched off though the key worked.
- Dragging a step: the rows no longer jump. The gap starts where the step
  was picked up, and as it moves the one it left closes while the new one
  opens, so the rows between slide over. Let go where it was picked up,
  nothing moves and nothing is added to undo.
- Three small jumps in the dashboard. A refusal outside a run ("Nothing
  reaches the projector while planning") is said over the top of the pane
  and no longer pushes the plan down and back. The mode switch keeps the
  mode it is going to in sight while its light slides there. A row no
  longer grows under the pointer and nudges the rows below it.
- The mode switch shows Run and Live again while planning: the fix above
  had cut it down to the lit pill.

## [0.7.0] - 2026-11-13

### Added

- A slide strip under On stage: a chip per verse (by its number), stanza,
  page or slide (`17a`, `17b` when one took two); click one to show it.

## [0.6.0] - 2026-11-13

### Added

- The media folders are watched: files added, removed or renamed show up in
  search a second later, even in a search already on screen.

## [0.5.0] - 2026-11-13

### Added

- An output picker: Settings → Output lists the screens and puts the stage
  on the one you pick, now and at every start or plug-in (Hyprland).

## [0.4.0] - 2026-11-13

### Added

- A plan can have its own stage look, saved with it: the swatch in the
  plan's header opens Settings on **This plan**.
- **Go on when done**, per step: a video moves the plan when it ends, an
  image, PDF, passage or black screen after its length (shared among its
  slides), with a countdown on its row. Off by default.
- Plan steps can be dragged to move them: the list opens a gap where they'll
  land and a card follows the pointer. A section brings its steps and lands
  only between sections. Esc lets go without moving anything.
- A folder can have its own bang (`!h` for the hymns), set in Settings or
  with `bang` in `config.toml`; `!f` still searches every folder.
- A double click on a result or plan step shows it at once; a single click
  still only lines it up.
- Downloaded YouTube videos unused for 30 days are deleted at startup.
- Thumbnails in the results and the plan: a picture's own image, a PDF's
  first page, a video's still, a YouTube video's still, and a passage or
  song's first slide in the stage look.
- Text too long for one slide at the smallest size is split into more
  slides (at lines, then sentences, then words, about even in length), and
  stepping goes through them.
- A stage look (Settings → Stage, or `[stage]` in the config): background
  colour and image, text colour, font (with installed fonts suggested), and
  text set as large as fits between a smallest and largest size. The
  dashboard's monitors and a sample in the settings show the same look.
- A ready check: Prepare sums up by the plan's name whether everything can
  be shown, and each step that can't says why (missing file, a kind the
  stage can't show, a YouTube download going or failed, an image link not
  downloaded); Run shows it under the plan's name.
- The plan step on stage shows how far in it is ("slide 2 of 5", "page 1
  of 3", "1:22 / 4:26") with a thin bar under its row.
- Path fields in the settings suggest folders (and Bible or colours files)
  as you type, ignoring case and accents; a click or Tab takes one and goes
  inside it.

### Changed

- A video starts playing as it goes on stage, instead of waiting paused.
- One screen instead of Prepare/Run and the live/plan modes. The plan is
  edited in place (click a step for its strip; Ctrl+A adds after it), the
  lower stage box shows what you're looking at or else the next step, and
  **Plans** lists your saved plans. Ctrl+R and Ctrl+P are gone.
- Section headers say their time in words over a bar ("12 min of 15 min
  planned", "6:40 of 15 min · on track"), and a section without one offers
  **Set a time**. New sections start without a time.

### Removed

- YouTube streaming: a video not downloaded yet waits for its download,
  since a stream started frozen or silent.

### Fixed

- A crash when a slide's text was laid out in a box with no height.
- YouTube and image search thumbnails, which never showed.

## [0.3.0] - 2026-11-13

### Added

- Live slots carry a search (`!yt`, `!b juan 3`): reaching one opens the
  search with it, and its row counts what was shown in it.
- Once something's on stage, ← → step its slides even with text left in the
  search box, until you type again.
- docs/ROADMAP.md: what's planned next, core and app.
- The Prepare view (Ctrl+R): the plan as a document with every name, length
  and budget a field, and the launcher beside it adding results after the
  selected step. "Add here" adds sections, live slots, black screens and
  notes; Alt+↑/↓ moves steps. Sections show whether their steps fit their
  budget while you plan.
- Settings in the app (Ctrl+,): media folders, Bibles, the Brave key and the
  colours file. Save writes `config.toml` and applies it without a restart.
- Plan sections with time budgets. Each section's header shows its time
  against its budget and whether it's on track, tight or over; the launcher
  shows the running section's time left and when the service should end.
  Step lengths come from the operator, the source, the loaded video, or a
  guess.
- YouTube results carry their length (`Resource::DURATION`).
- `colors` in the config names a Matugen-style JSON file of colour roles;
  the dashboard follows it and recolours when it changes.

### Changed

- In Run, clicking a plan step lines it up in the preview instead of putting
  it on stage; Enter shows it and moves the plan there. Editing the plan
  moves to Prepare.
- The dashboard has three panes: the plan, a launcher (search and results),
  and the stage with the preview or the plan's next step. A "live" or "plan"
  chip says which mode you're in; Ctrl+P switches.
- Before the service starts, Ctrl+A adds to the end of the plan instead of
  the start, so a plan built in order keeps it.
- A typed bang turns into a chip beside the search box instead of staying
  in it next to its chip; Backspace in the empty box takes the chip away.
- Typing always goes to the search box. The shortcuts that were letters move
  to Ctrl: Ctrl+B blackout, Ctrl+A add to plan, Ctrl+Space play/pause. ← →
  step only while the search box is empty, and Esc clears it.
- The look follows Material colour roles, with Inter type and Material
  Design Icons. See docs/DESIGN.md.

## [0.2.0] - 2026-11-12

### Added

- Search bangs: `!b juan 3` asks only the Bibles, `!f` only the media
  folders. An empty search box lists them, and Tab completes one. Sources
  declare their bang through `Source::bang`.
- `!yt` searches YouTube through `yt-dlp`. Results preview and download
  like a pasted link.
- `!gi` searches images through the Brave Search API, with SafeSearch
  strict. It needs `brave_api_key` in the config.
- Sources can be on request (`Capabilities::on_request`): only their bang
  asks them, and the dashboard waits for Enter before searching them.
- The stage shows images from links, downloaded into
  `~/.cache/lantern/images`, falling back to a source's thumbnail.
- A YouTube video needed before its download is done streams from YouTube's
  HLS playlist while the download goes on, instead of showing black until
  the file arrives. Streams can't be scrubbed or replayed.

### Changed

- The dashboard is a launcher: one search box, one list (results, bangs, or
  the plan with Ctrl+P), the preview beside it, and what's on stage in a bar
  along the bottom.

## [0.1.0] - 2026-11-06

### Added

- `lantern-app`: the desktop app (binary `lantern`), an iced dashboard window and a
  fullscreen stage window that follows the engine.
- `lantern-app`: the stage shows text, images, local video and PDF pages, reports page
  counts, timelines, positions, the end and failures back to the engine, shows black for
  anything it can't show, and preloads the preview and the next plan step.
- `lantern-app`: YouTube links download ahead of time with yt-dlp into
  `~/.cache/lantern/youtube` and play from there; the dashboard shows the download state.
- `lantern-app`: `~/.config/lantern/config.toml` (or `LANTERN_CONFIG`) lists media
  folders and Bibles, indexed in the background at startup.
- `lantern-app`: the operator dashboard, with search results grouped by source, preview
  and take, the plan with its current step, a transport with a timeline and the ended
  state, blackout, and keyboard shortcuts.
- `lantern-app`: save, open and start plans from the dashboard (Ctrl+S, Ctrl+O, Ctrl+N),
  rename a plan by clicking its name, see unsaved changes, and reopen the last plan at
  startup. Plans live in `~/.local/share/lantern/plans`.
- Releases: `scripts/release.sh X.Y.Z` versions and tags, and a pushed tag publishes a
  GitHub release with a Linux build and its changelog notes.
- `scripts/e2e.sh`: runs the real app on headless Hyprland outputs from a script and
  screenshots both windows. Plans go to a fresh data folder per run, or `E2E_DATA`.
- `lantern-resource`: `Resource`, `Kind`, `Location`, `Query` and the `Source` extension trait.
- `lantern-searcher`: in-memory index with accent folding, prefix and typo matching;
  federated search streaming results from live sources.
- `lantern-orchestrator`: plans with show/live/blank/note steps, JSON persistence,
  sessions with an edit-safe cursor and a log of everything shown.
- `lantern-orchestrator`: `Plan::default()`, an empty "Untitled" plan.
- `lantern-showman`: stage model with preview/program, frames, playback and blackout,
  plus serializable events for the stage window.
- `lantern-showman`: `SceneId` on every scene, and `Media` (`Frames`, `Timed` or `Failed`)
  for how it is presented. Timed scenes can reach `Playback::Ended`.
- `lantern-showman`: `MediaReport`, so a stage window can report a page count, a timeline,
  a position, the end, or a failure for one scene.
- `lantern-showman`: `StageState::apply`, the reducer the Showman and every window share,
  and `StageState::scene` to find a scene by id.
- `lantern-engine`: facade tying everything together, plus a terminal demo.
- `lantern-engine`: `report`, plus `clear`, `clear_preview`, `set_blackout`, `toggle_blackout`,
  `goto_frame`, `play`, `pause`, `toggle_playback` and `seek`.
- `lantern-engine`: the demo has `:seek SECS`, `:frames N` and `:end`.
- `lantern-source-local`: local folders source.
- `lantern-source-link`: pasted links source (YouTube, direct files, web pages).
- `lantern-source-bible`: offline Bible source. Loads translations from JSON or TSV,
  indexes every verse, and parses Spanish/English references (`jn 3 16-18`,
  `1 Co 13:4-7`, `primera de Juan 4`) into passages with one slide per verse.

### Changed

- Minimum supported Rust version is now 1.99.
- CI runs on `main` and pull requests: the whole workspace on Linux with GStreamer, and
  the engine crates on Windows and macOS.
- `subscribe` returns a `StageFeed`, the snapshot and the receiver taken under one lock.
- `Showman::take` returns `bool`.
- Every stage action through the engine is logged when it puts a new scene on program.

### Removed

- `Engine::with_stage`. Use the engine's stage methods.
- The `Showman` re-export from `lantern-engine`.
- `Showman::set_frame_count`. Use `report` with `MediaReport::Frames`.
- The `Scene` fields `frame`, `frame_count` and `playback`, and `Playback::Static`. Use `Scene::media`.
- `Kind::is_timed`. A stage decides what it can play and reports it.
