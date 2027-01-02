# Changelog

All notable changes to this project are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

The desktop app is new: rebuilt on Tauri v2 and Svelte 5, with two modes, Plan
and Show. This section says what changed since 0.7.0. What `main` had in
between and the new app doesn't is under *Removed*.

### Added

- Rebuilt the desktop app on Tauri v2 and Svelte 5 with a Center-Stage Plan mode
  (Play, Stage, Backstage), true 1920x1080 scaled Preview/Program monitors, 3-slot
  Overlays (Logo, Alert/Lower-third, Corner clock), instant bang chips, and native
  folder/file pickers.
- **Two modes, Plan and Show** (Ctrl+1, Ctrl+2). Planning never reaches the
  projector. Lantern opens in Plan, on the plan changed last. Show runs the
  plan, or whatever is looked up when there is none; what was shown can be
  kept as a plan.
- **The preview and TAKE.** What comes next is on the preview; TAKE, or Next
  after the last slide, puts it on. A search result is queued ahead of the
  plan's next step, or played now (the switch beside the search, or Settings).
- **Back to the plan** (Esc) after a detour returns to exactly where the plan
  was left: the same step, slide or page, and a video or song paused at the
  point it had reached.
- **Cover** (Ctrl+B) hides the picture, the sound or both. While it is on,
  Next and Back only lift it, onto the same slide.
- Ctrl+Z in Show puts back what was on before the last take, held as it was,
  or a queued thing just removed.
- A plan saves itself after each edit. What happens in a show stays in that
  show's own copy and never changes the plan's file.
- Each show is kept as it happens, in `~/.local/share/lantern/shows`. After a
  crash Lantern comes back in it, and **Pick up** puts back what was on: the
  slide or page, a video or song paused within a few seconds of the point it
  had reached, and the show's clock running from when it started.
- Ending a show with something no plan has says where the show's log is kept.
- Sections can go straight on, loop (a number of rounds or for ever) and mix
  their steps in a new order each round, beside having a time budget.
- A step can have a sound of its own, music under a passage or a still. It can
  keep playing through the rest of its section, and goes down under a step
  that has a sound of its own.
- A look of its own for a plan, a section or a slide: backdrop, dimming, font,
  size, colour, and four layouts for a text slide.
- Sound files play: an `.mp3`, `.wav` or other sound file goes on stage like
  anything else, with a timeline, and what was on stage stays up.
- PowerPoint files (`.pptx`, `.ppt`, `.ppsx`, `.pps`, `.odp`) show as slides,
  stepped through like a PDF. It needs LibreOffice; animations and transitions
  don't play.
- `!t` finds a clock, a timer that counts up, and countdowns (`!t 7`,
  `!t 10:30`). `!x` shows what you type after it: ` | ` starts a new line and
  ` || ` a new slide.
- While a Bible passage is on stage, its lower right corner says the verse and
  the Bible ("Juan 3:17 · RVG"). `no_reference` in `[stage]` hides it.
- Every word on the stage has a faint halo, and a picture is dimmed under text
  (`dim` in `[stage]`, 60% unless set), so words read over any picture. A lower
  third's band is glass, tinted by `band` or the theme.
- A file outside the media folders can be shown: paste or type its path in the
  search, or paste a file copied in the file manager.
- A media folder can have a bang of its own (`!h`), and a **names file** with
  titles for files named by number or code. A number finds the file numbered
  so: `4` finds `004` first.
- `!yt` searches through the YouTube Data API with your own key, or through
  yt-dlp if you choose it.
- **A remote on your phone**: next and previous, play or pause, blackout, clear,
  back to the plan, any step of the plan, and a search of its own. It opens
  from a QR code with nothing to install, on the same network or over
  Tailscale. Off until you turn it on.
- **Each phone is paired by name.** The remote's QR code pairs one phone, which
  says its name and connects by itself from then on, for as long as the
  computer's address stays the same: at another one, such as Tailscale's, it is
  removed and paired again. The status menu lists the paired phones, each with
  **Remove**, and **New code** replaces the QR code. A phone that used the remote
  before has to be paired again.
- **A phone can be just a clicker.** In the status menu each paired phone is an
  **Owner**, with the whole remote, or a **Clicker**, with only Previous and
  Next, anywhere or kept to one section of the plan, for a speaker.
- The screens stay on and notifications wait while a show of a plan runs or the
  stage is open. For a notification service that can't be asked,
  `on_service_start` and `on_service_end` name commands to run.
- A Windows download: `lantern.exe` with poppler for PDFs beside it. LibreOffice,
  for PowerPoint files, is installed apart.
- `lantern --version` and `lantern --help` answer and exit without reading config
  or touching the desktop; unknown arguments exit with code 2.
- For extension authors: a resource can say which folder it was found in
  (`Resource::folder`), and plan files carry a `schema_version`; one from a
  newer Lantern fails to open with a clear error.

### Changed

- **Building needs Bun and WebKitGTK 4.1** in place of GStreamer:
  `bun install --cwd ui --frozen-lockfile && bun run --cwd ui build`, then
  `cargo build --release -p lantern-app`.
- **A plan saved by this version can't be opened by an older Lantern.** One from
  an older Lantern opens here. Its loops, drawn orders and joined steps become
  its sections' settings where a section can say them; a loop until a time of
  day becomes one without end, and what no section can say is let go.
- YouTube videos play in YouTube's own player, inside the stage window, and
  always from the network.
- The stage window opens when you ask for it (F7), not with the app. On
  Hyprland it goes to `stage_output`.
- An older config still loads. `[keys]`, `no_motion`, `always_download`,
  `see_through` and `no_blur` in it do nothing.

### Removed

Left out of the Tauri app on purpose, by the owner's decision of 2026-12-25
([ADR 12](ARCHITECTURE.md)):

- **Unlock to edit** (Ctrl+E). A plan can't be edited while its show runs.
- **The Keep / Let go question** as a show ends. The show's log keeps its
  changes, and Lantern says where it is.
- **Changing keys**: `[keys]` in the config and Settings → Keys.
- **Export and Import** of a plan with its media in one `.lantern` file.
- **The ready check** and the look round before a service starts.
- **Making templates.** A new plan given an old template's name still starts
  from it.
- **Rehearsing** a plan or a section.
- **Filling a section to a time.**
- **Setting a step's fade-in and fade-out.** Those in an older plan still play.
- **Clearing the stage from the dashboard** (Ctrl+Shift+B). The phone remote
  still has Clear.
- **On the phone**: volume and mute, the folder tiles and the picture of the
  stage.
- **The `no_motion` and `always_download` settings.**

Gone with the old app:

- `lantern-web`, the program that showed YouTube's player in a window of its
  own, and its "Pick on YouTube" window.
- **GStreamer.** The system's webview plays videos and sounds, with the codecs
  it has.
- Downloading YouTube videos ahead and playing them through yt-dlp, which now
  only searches.
- Redo (Ctrl+Shift+Z), and Ctrl+S: there is nothing left to save by hand.
- Renaming, copying and deleting a plan from the app, and adding live slots,
  notes, black screens or standby items. Older plans keep theirs.
- Giving a step a second item, for now: a picture or text beside what it shows,
  or in a band across its foot. A picture or text a plan already has there
  still shows on the projector; a PDF may show only its file's name. The app
  can't change it or take it off.
- Choosing the stage's screen in Settings: `stage_output` in the config names it.
- The scripted run of the app (`scripts/e2e.sh`), until a follow-up brings a
  driver for Tauri.

### Fixed

- Text too long for one slide is split into more slides again instead of being
  cut off on the projector. `min_size` is what long text is split for, no longer
  a limit: a slide that still doesn't fit, as on a projector narrower than 16:9,
  is set smaller, down to half of it.
- A text's longest line no longer wraps with room to spare beside it, which cut
  the first and last lines off hymns and lists. A long "Lower third" text is set
  smaller instead of losing its first lines. A word too long for the slide, such
  as a web address, is broken at its edge instead of running off it.
- A short heading above a long paragraph, or a short closing line below it, no
  longer gets a slide to itself. A short heading further down goes to the next
  slide with its paragraph when the text ends with a long paragraph. When it
  ends with a short line, such as a quote's source, the short lines further up
  aren't moved. In the styles with a title, only the slides that start in a
  text's first line are set as a title: those that start further down are no
  longer set in bold as if they started with one.
- After a crash, Lantern no longer offers a show nothing was done in instead of
  the real one cut short before it: with no other to offer, it opens the plan
  that show was started with. A notice in the dashboard names the show files it
  couldn't read, or says why a show cut short can't be picked up.
- A step that goes on by itself now takes what is queued instead of skipping
  it, and its sound ending during a detour no longer moves the plan on.
- Undoing the first step of a plan opened over something already on stage puts
  that back instead of clearing the projector. Undo take also skips the same
  picture or page taken twice, and brings the detour back after **Back to the
  plan**. A page count that arrives while the document is on corrects the log.
- Autosave no longer overwrites a plan file changed outside Lantern (your plan
  goes on in a copy beside it), and saving the settings no longer overwrites a
  `config.toml` that can't be read or was edited outside Lantern.
- A plan edit a running show can't take now says why, instead of being dropped
  silently or leaving an undo that does nothing; keeping a show again after its
  log failed writes the same file, not a second one.
- Opening or creating a plan during a no-plan show now ends the old show so the
  opened plan plays and "Keep as a plan" saves its steps to disk.
- The phone remote now displays 1-based slide numbers and binds loopback only
  during isolated runs; remote restarts no longer stall the stage.
- The phone remote shows **Back to the plan** whenever something is played now
  off the plan, as the dashboard does.
- Isolated runs (`scripts/isolated.sh`) start from an allow-listed environment
  with a private runtime dir, and their phone remote takes any free port.
- A PDF or presentation turns its pages on the projector without black between
  them.
- When the last show can't be picked up after a crash (a newer Lantern kept it,
  or its plan is damaged), Lantern opens the newest plan, and its log names the
  show. When a show is picked up, the log names any lines it couldn't read. A
  plan file marked format 0 is reported as damaged, not as one from a newer
  version.
- Plan's preview shows an image step's picture instead of black.
- Show's screens agree on what is on and what comes next:
  - The preview draws the next step with its own look, not the look of the step
    on air.
  - A step that is one page of a PDF or deck has that page as its thumbnail, not
    the file's first.
  - A renamed step goes by its new name on the monitors, **TAKE** and the phone,
    also while a live slot or a note after it leaves it on.
  - The phone's **Next** names what **TAKE** puts on: the step picked or what is
    queued, not always the plan's next step.
  - The monitors and the phone write the page the same way, `2 / 5`, and
    `2 / …` while the pages are still being counted.
  - **TAKE** works on a live slot or a blank step, which have nothing to preview.
  - A section with a step you jumped over stays open in the plan instead of
    folding away as finished, and the phone doesn't dim that step as done.
- A PDF or presentation that can't be read says so in the preview when it comes
  up next, and is no longer read again and again.
- YouTube videos play on the projector again, from a pasted link or `!yt`.
  YouTube refused every one with error 153, leaving the stage black.
- A web page, or a picture that can't be loaded, leaves the backdrop on the
  projector (for a second item, its title) instead of a broken-image mark, and
  the monitors that show it say why. So does the phone for what is on, while
  the stage is open. For a picture under a sound, nothing says why.
- A step that goes on by itself no longer leaves early, by the length of its
  fade out, when what it shows failed and doesn't fade.
- Two changes close together no longer leave the projector or the dashboard on
  the older one.
- The projector never shows the mouse pointer.
- Holding Space or PgDn no longer races through the plan, Esc closes a popover
  before it ends a detour, and a dialog takes the keyboard as it opens.
- On Hyprland, the keyboard stays with the dashboard when the stage opens on
  another screen.
- Closing the stage while it is on air takes a second press.
- Show mode's controls now wrap in a narrow window, and stay in view while the
  slides above them scroll, instead of clipping Take, Back and Undo off-screen.
- A picture or page that doesn't fill the screen has plain bars beside it, not
  strips of the stage's image.
- A step that is one page of a PDF or deck, in a plan made with an earlier build
  of `main`, shows that page alone. It showed the file's first page, and Next
  went through the rest of the file. A page its file no longer has says so.
- What you are typing in Plan as you press Ctrl+2 is saved in the plan, except
  a slide left with no words, which keeps its old ones. A slide's words went
  only to the show's log, and a section's title or time budget and a clock's
  settings were lost.
- A plan whose file can't be written says so in the dashboard. Only the log did.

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
