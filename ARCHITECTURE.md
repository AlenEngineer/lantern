# Architecture

This document explains how lantern is put together and why. Read it before
making structural changes. Update it when you make one.

## Goals and non-goals

**Goals**

- **One place for planned and live presenting.** Steps prepared ahead of
  time and on-the-fly searches are first-class and mix freely.
- **The core manages media, not media types.** Indexing, searching,
  ordering and staging don't care whether something is a hymn, a YouTube
  video or a PDF. Knowledge of specific sources lives in extensions.
- **Fast and offline-first.** Local content is indexed in memory. The
  network is optional, and a slow source never delays a fast one.
- **The audience only sees what the operator chose.** The stage is a
  separate output with its own state.
- **Native.** The engine is an in-process library, no server. The two
  things beside it (the YouTube player and the phone remote) are small and
  optional, and the engine knows neither (ADR 1).

**Non-goals (for now)**

- Rendering. The engine decides *what* is on stage. Drawing it (decoding
  video, rasterizing PDFs, embedding YouTube) is the UI's job.
- Multi-operator control. One operator drives; a phone is a remote for
  that operator, not a second one.
- Editing media (slide authoring, video trimming).

## The big picture

```
                     ┌───────────────────────── Engine ─────────────────────────┐
                     │                                                          │
  Source (local) ──┐ │  ┌──────────── Searcher ────────────┐                    │
  Source (bible) ──┤ │  │ scan ─▶ Index (in memory)        │──▶ Hits            │
  Source (link) ───┼─┼─▶│ search ─▶ live sources (threads) │──▶ SearchStream    │
  Source (youtube)─┤ │  └──────────────────────────────────┘                    │
  Source (brave) ──┤ │                                                          │
  Source (clock) ──┤ │                                                          │
  Source (text) ───┘ │                                                          │
                     │                                                          │
                     │  ┌──── Show (orchestrator) ───────┐   ┌─── Showman ────┐ │
     Dashboard  ◀───▶│  │ Plan: [Show][Live][Blank]...   │──▶│ preview        │ │
     (operator)      │  │ log: place, way back, copy     │   │ program, media │─┼──▶ Stage window
                     │  └────────────────────────────────┘   │ blackout       │◀┼─── (audience)
     Phone remote ◀─▶│                                       └────────────────┘ │  report(id, ..)
     (HTTP)          └──────────────────────────────────────────────────────────┘
                                 the dashboard, stage and remote are `crates/app`
                                 (with `crates/remote`); the engine knows none of them
```

Dependency graph (arrows point to dependencies; all 16 workspace members
are here):

```
app (lantern) ──▶ engine ──┬──▶ searcher ─────────┐
   │                       ├──▶ orchestrator ──┐  │   (orchestrator also ──▶ showman)
   │                       └──▶ showman ───────┴──┴──▶ resource
   │
   ├──▶ remote       (depends on no lantern crate)
   ├──▶ web-protocol ◀── web (lantern-web) ──▶ sources/link
   └──▶ all seven sources, to register them

sources/local, sources/bible, sources/brave,
sources/clock, sources/text, sources/link ──▶ resource
sources/youtube ──▶ resource, sources/link
```

`resource` is the only crate everybody depends on, and it has no internal
dependencies. Sources depend only on `resource`, except that `youtube`
builds its results with `link`'s `youtube_video`, so every YouTube video is
the same kind of resource wherever it was found. The engine never depends on a
concrete source (its tests do; its normal dependencies don't). Only the app
knows which sources exist and decides which to register. `remote` knows no
other lantern crate: the app tells it what to show and what a command does.
`web` links neither the engine nor the app, only `web-protocol` and `link`.

How to run it is in the [operator guide](docs/GUIDE.md), how to embed the
engine without the app [below](#using-the-engine-on-its-own), and what is
planned in the [roadmap](docs/ROADMAP.md).

## Core concepts

### Resource (`crates/resource`)

A `Resource` is anything that can go on stage. It is a **self-contained
snapshot**: id, title, subtitle, `Kind`, `Location`, tags and free-form
`meta`. Plans store resources by value, so a saved plan keeps working even if
the source that produced it is gone or has been re-indexed.

- **`Kind`** says *how to present* it: `Image`, `Video`, `Audio`, `Document`,
  `Presentation`, `Web`, `Text`, or `Other(String)` for extensions. A YouTube
  video and an `.mp4` are both `Video`.
- **`Location`** says *where the content is*: `File(path)`, `Url(string)`, or
  `Inline(text)` for lyrics, verses and announcements. In inline text, blank
  lines separate slides.
- **`ResourceId`** is `"<source-id>:<key>"`. The prefix tells the engine
  which source owns the resource. The key must be stable across scans, and
  is short and on one line: never the content itself. An id names the
  thing, not what it says: a text written in Lantern gets a fresh id and
  keeps it when its words are edited (text typed after `!x` is named by a
  hash of its words). So whether two resources show the same is
  `Resource::shows_same` (the id and the `Location`), not the id alone.

### Source, the extension point

```rust
pub trait Source: Send + Sync {
    fn id(&self) -> &SourceId;
    fn name(&self) -> &str;
    fn capabilities(&self) -> Capabilities;           // { scan, search, on_request }
    fn bangs(&self) -> Vec<&str>;                     // ["b"] for `!b juan 3`; default is none
    fn scan(&self) -> Result<Vec<Resource>, SourceError>;   // default: empty
    fn search(&self, query: &Query) -> Result<Vec<Resource>, SourceError>;  // default: empty
}
```

A source declares one or both capabilities:

| Capability | Called when | Results go to | Good for |
|---|---|---|---|
| `scan` (indexed) | on reindex | the in-memory index | local folders, downloaded hymnal, offline Bible |
| `search` (live) | on every federated search | straight to the caller | YouTube, web search, Bible APIs, pasted links |

A live source can also be **on request**: it is only asked when the query
names it with its bang (`!yt amazing grace`), never by a plain search. That
is for slow, remote or metered sources (YouTube through its Data API or,
when the operator chose it, `yt-dlp`; the Brave image API), so typing
doesn't start a request on every pause. The dashboard
searches them when Enter is pressed.

**Bangs.** A source names its bangs with `bangs()` (default: none), and may
answer more than one. `Searcher::parse(text)` reads a leading `!bang` into a
`Query` whose source filter holds every source with that bang (all the
Bibles share `!b`), plus a `Scope` the UI shows. `Searcher::bangs()` lists them for
completion.

The Bible source (`sources/bible`) uses both. One source serves one translation:

- **Scan** emits one resource per verse (`bible-rv1909:John.3.16`, titled
  `Juan 3:16`, with the text inline), so the index finds verses by their
  wording. Verse text is indexed at body weight, so a file whose *title*
  matches still ranks above a verse that only mentions the word.
- **Search** parses references and returns the whole passage as one
  resource with one slide per verse. Book names work in Spanish and English,
  with or without accents, abbreviated (`jn`, `Hch`, `1 Co`), with ordinals
  (`primera de Juan`, `II Reyes`) or `San`. Unambiguous prefixes work too.
  Several references can be joined with `;`. A trailing `:` or `-` while the
  operator is still typing doesn't break parsing.
- Book data and reference parsing (`Book`, `Reference`) are public. A future
  online-API source can reuse them and only fetch the text.

### Clocks and typed text (`sources/clock`, `sources/text`)

Two small sources for things the operator makes up on the spot, not finds.
Both produce `Kind::Text` resources.

- **`sources/clock`** (bang `!t`) is indexed and live. The usual ones
  (clock, timer, a few countdowns) are scanned, so a plain search finds
  them. Behind the bang, `!t 7` is a seven-minute countdown and `!t 2:30` is
  one of two and a half minutes, and also one to half past two. The
  resource's `clock` meta (`now`, `up`, `down:<seconds>`,
  `until:<minutes after midnight>`) says what it counts, and `Clock::of`
  reads it back. The text changes every second, so the app draws it from
  that and from when it went on stage; the inline text is only a name.
- **`sources/text`** (bang `!x`) is live only, and answers only behind its
  bang: `!x Bienvenidos` puts "Bienvenidos" on stage. ` | ` starts a new
  line and ` || ` a new slide, since the search box has one line.

### Searcher (`crates/searcher`)

**Index.** An inverted index in a `BTreeMap<term, postings>`.

- Text is *folded* (Unicode NFD, combining marks removed, lowercased), so
  `cancion` matches *Canción*, and then split into words.
- Each posting stores the weight of the field where the term was found:
  title 3, subtitle/tags 2, inline body 1.
- Every word of the query must match a term. An exact match scores ×2. A
  prefix match (a range scan over the sorted map) scores ×1. Only if
  neither finds anything, a typo match (one edit, including swapped
  letters) scores ×0.5.
- A query that starts the title, or appears in it, gets a bonus.
- An empty query returns everything that passes the filters, so the
  dashboard can browse e.g. "all videos".

At church-library scale (tens of thousands of items) this stays well under
a millisecond per keystroke and needs no external search engine.

**Federated search.** `Searcher::search(query)` returns a `SearchStream`:

1. The index answers synchronously and is always the first event.
2. Each live source runs on its own thread, and its results arrive as soon as
   it finishes. A failure is reported as an event without affecting the others.
3. Every search has a monotonically increasing *ticket*. The UI drops streams
   that are no longer the latest, so late results from a slow source can't
   overwrite newer ones.

Scores are only comparable within one batch. The UI shows batches as
groups ("Local", "YouTube"...), not one merged list.

**Reindexing** scans all indexed sources in parallel *without* holding the
index lock, then swaps each source's entries in. If a scan fails, the
source's previous entries are kept, so unplugging a drive doesn't empty the
library mid-service.

### Orchestrator (`crates/orchestrator`)

A **`Plan`** is an ordered list of **`Step`**s with stable `StepId`s. Each
step has a label, private notes, and an **`Action`**:

- `Show { resource }`: put this on stage.
- `Live { hint, shown }`: a slot for searching on the fly. `hint` is an
  optional preset query (e.g. "videos only"). `shown` is read from older
  plans but no longer written: what was shown in the slot is in the
  service's show, as takes for that step.
- `Blank`: clear the stage.
- `Note`: a reminder for the operator. The stage is left alone.

Plans serialize to JSON.

A **`Session`** walks a plan. Its cursor is a `StepId`, not an index,
so the plan can be edited mid-event (add a song, reorder) without losing your
place. It keeps what a walk needs beside the plan: how many times each loop
has gone round, the seed drawn orders come from, the time of day, and the
plan's undo history. A rehearsal, or a walk outside a service, keeps its
place in it. A service keeps its place in its `Show`: the engine stands its
session at the show's step before each move (`Session::stand_at`) and has
it follow the show's copy of the plan (`Session::follow_plan`).

The two working modes meet here:

- **Planned → live.** Reach a `Live` step and search. Whatever you show is
  taken for the slot.
- **Live → planned.** "Add after current" turns something you just found
  into a step.
- **Detours.** Show anything at any time with `show_now`. The cursor
  doesn't move, and `back_to_plan` puts back exactly what the detour
  left.

A **`Show`** is a service as it was performed: an append-only log of
`ShowEvent`s (took this from the plan, a search, the shelf or history; reached
a step; moved to that frame or point; played, paused, played to the end; the
stage found a timeline or its length; went black, cleared; back to the plan;
edited the plan; ended; and the operator's answer about the copy's changes,
kept or let go, the one kind taken after the end), each with its time,
after a header naming when it started and a snapshot of the plan it ran. What
the run needs is a pure fold of that log: where the service is (step, frame,
media point, and playback: audio and video go on playing, as the stage plays
them, and change by the stage's own rules, `Timed::reported`, `play`, `pause`,
`seek` and `end`, which the stage's own operations are tested against), where "back
to the plan" returns to (the last place on the plan before the current detour,
frame and all; nothing once the plan is rejoined), when each step was first
reached, the elapsed time, everything shown, and the service's own copy of its
plan, which is the snapshot until the first `Edited`, then the plan the last
`Edited` holds. Each edit keeps its `PlanCommand` to name it, and the plan it
made, worked out by `Recording::edit`, the only way an
edit is recorded; reading the log back takes that plan and never runs a command.
Not in the log: how many times each loop has gone round and the seed drawn
orders come from, which `Session` keeps, so a crash loses them (a loop picked
up after one starts its rounds again), and the undo of edits made during the
service, which a crash loses too. The three are kept apart:

- **`Plan`**: what was prepared. Its file changes only when the plan is
  edited as a plan, never by running it.
- **`Show`**: what happened while it ran. Mid-service edits go into the show's
  copy, not the plan's file, and nothing the run did is written into the plan.
- **`Session`**: the walker. In a service it walks the show's copy from
  the show's place, and keeps only what the log doesn't: loop rounds, the
  seed and undo.

A `ShowStore` keeps each show as `<folder>/<id>.jsonl` (the app uses
`<data>/lantern/shows/`): the header line, then one
line per event. A **`Recording`**, which `create` and `resume` return, is the
only way an event reaches the file: it writes the line and flushes it to disk,
then folds the event in, so the show in memory and its file never disagree,
and each event is kept as its line reads back. It holds a lock on
`<id>.lock` beside the file, so two Lanterns never record one show. The id is
the start time in UTC, so names sort by time. Reading passes over a cut-off or
garbled line and reports it, so a crash mid-write loses at most the event
being written; `latest_unfinished` finds the newest show without an `Ended`
to recover after a crash, and stops at a show a newer version wrote that
may not have ended (`ShowError::Newer`: its log, or a plan in it, the
header's or an edit's, is in a newer `Format`), so it never offers an older
show in its place. A show whose plans only are newer is in a log this
version reads, and is passed over once that log says it ended; a log in a
newer format may not have ended, for all this version can read. `list`
lists such a show as `Listed::Newer`. `resume` cuts a torn last line away
before recording on. A last line that lost only its newline, the header
included, is whole: it is read, and `resume` gives it its newline back.
`waiting` lists the ended shows
whose copy's changes aren't answered yet (`Show::waits_for_answer`),
reading every show file in full, and `answer` appends an answer to one no
recording holds.

Two things the app shows are worked out here, with no screen in them:
**`fill`** chooses, from lengths alone, the things that come to the time
or the number asked for a section, and a **`Rehearsal`** walks a plan or
one section on a clock of its own, with nothing put on stage. A session
also counts its plan's changes (`Session::revision`, and
`Engine::plan_revision`), so a caller can tell the plan is as it was
without copying it. `Plan::commands_to` finds the commands that turn one
plan into another, where commands can: the engine uses it to log an edit
made in place during a service as `Edited` events.

### Showman (`crates/showman`)

Showman is the model of the audience window. It doesn't draw anything.

- **Program**: what the audience sees.
- **Preview**: what the operator has lined up. `take()` moves it to
  program. This is the safety net for live search.
- **Blackout**: hides the stage without forgetting the program.
- **Scenes**: a `Scene` is a resource on stage, with a `SceneId` and a
  `Media`. An id is never reused, and `take()` gives the scene a fresh id
  as it moves from preview to program.
- **Media**: one of three shapes. `Frames` has a current frame and a count
  (stanzas, pages, slides). `Timed` has a playback state, a position and a
  duration. `Failed` means the stage can't present the scene. The Showman
  guesses the shape from the resource, and the stage window corrects it.
- **Playback**: timed media starts *paused*, because pressing play should be
  deliberate. Only the stage can report `Ended`. From there, play replays
  from the start and a seek returns to paused.
- **Reports**: a renderer sends a `MediaReport` about one scene, by id: a
  page count, a timeline, a position, the end, or a failure. A report for a
  scene that has left the stage is ignored. Inline text ignores `Frames` and
  `Timeline` reports, because the Showman splits it into frames itself.
- **Fades**: a scene can carry a `fade_in`, and `fading_out` says that
  what is on is fading out. Both are lengths, not clocks: the renderer
  starts a fade in when it has the scene ready, and a fade out when it
  hears of it, and does the fading (loudness, and the stage with nothing
  on laid over the picture). Another program or another slide ends a
  fade out.
- **Look and layout**: the stage state carries its `Look` (background and
  how text is set), and a scene carries its `Layout` (alone, beside a
  second thing, or over a band across its foot). The Showman only holds
  them: the engine says what they are, and a renderer draws them.

Windows don't poll. `subscribe()` returns a `StageFeed`: a snapshot and a
receiver made under one lock, so no event is lost or counted twice. A window
applies each `StageEvent` to its copy with `StageState::apply`. That is the
same function the Showman uses to change its own state, so the copy always
equals the original. A report that changes a scene arrives as a `Media`
event that carries the result. Events are serde-serializable, so they can
cross into a webview or another process unchanged.

### Engine (`crates/engine`)

The engine is what a UI embeds. It owns the `Searcher`, the run (`Run`:
the plan as prepared, the show and the session that walks it) and the
`Showman`, and keeps them consistent. It doesn't re-export `Showman`, so
the engine is the only way to change its stage.

- `next()` / `prev()` behave like a presentation clicker: next frame if
  there is one, otherwise next step. Reaching a step *performs* it
  (`Show` → stage, `Blank` → clear, `Live`/`Note` → nothing). A step
  with a fade out that still has something on stage fades it out first.
  The renderer calls `faded(scene)` when it has, and the plan goes on.
  `next()` again during the fade goes on at once. A step that goes on by
  itself, its time up or its own sound or video ended, goes on with
  `go_on_by_itself()`: the same, except that a document whose pages the
  stage hasn't counted yet is one page, the one its time was given to,
  so the plan never turns by itself to a page that may not be there.
- `preview` / `take` / `show_now` handle off-plan content.
- `clear`, `clear_preview`, `set_blackout`, `toggle_blackout`,
  `goto_frame`, `next_frame`, `prev_frame`, `play`, `pause`,
  `toggle_playback` and `seek` are the other operator controls.
- `off_plan()` is the current step while the stage shows something that
  isn't it.
- The stage's look and the layout of what is seen follow the plan: the
  look is the current step's (`Plan::look_at` over `set_default_look`),
  and the layout is the current step's while the stage shows what that
  step puts on. Both are kept after every operator action and plan edit.
  A plan loaded while something is on leaves that look until something
  else goes on.
- `report(id, report)` is how a stage window tells the engine what it
  learned about a scene.
- `stage()` returns a snapshot, and `subscribe()` returns a `StageFeed`.

Every operator method runs through one private function, `operate`. It
takes the locks in order, notes what the stage held, runs the action, and
records in the show what changed (`Run::derive`): a new scene on program is
a `Took` (from the plan, a search or the history), an emptied stage
`Cleared`, a new step `Reached`, a turned slide or a sought point `Moved`,
play and pause, black. `Moved` also says where the stage was found to be,
which no operator did: a playing timeline's point every `BEAT`, a playhead
that drifted from the show's clock, and on a restart. A renderer's report
of a timeline or of its end is recorded by `report`. Nothing is recorded
beside the show.

#### A service

Outside a service the engine runs the plan as prepared, with an idle show
kept in memory only, so rehearsing and looking at things leave no trace.
`start_show(file)` starts a service of the plan as prepared:

- Its show is created in the store, with a copy of the plan. Edits during
  it go to the copy, as `Edited` commands (`Plan::commands_to` finds them
  for an edit made in place). An edit no command can make (the list is
  `Plan::commands_to`'s: loops, drawn orders and joins, the look, the
  shelf, folders, Bibles, a note made) is refused and said once by
  `refused_edit`. The plan as prepared, and its file, stay as they were
  before the service; whether to keep the copy's changes is the
  operator's answer, recorded with `answer_show` (during the service for
  a grown plan kept, else after its end, in its file), and `shows_waiting`
  lists the shows still to ask about. `plan_revision` counts the plan that runs; `prepared_revision`
  and `plan_and_revision` the prepared one, which is what is saved.
- Where it is, the way back, when each step was reached and the clock
  come from the show. A file that can't be written stops being written,
  and the service goes on in memory (`show_trouble`).
- `end_show` records `Ended`.
- `unfinished_show` and `resume_show` take up a service a crash cut short;
  `unfinished_show` refuses with `ShowError::Newer` where a newer version's
  service that may not have ended comes first.
  A timeline that was playing is recorded paused where the log last knew
  it to be (the time of its last event): the time down is no play. While
  something plays, `report` writes down the point it has reached each
  time 5 s (`BEAT`) have gone by with nothing logged, so a crash loses at
  most that much of where it was. Nothing
  goes on stage until `pick_up`, which puts back what was on, at its frame,
  paused at its point, and black if it was, and records nothing: the log
  says so already.

Decisions about the verbs, pinned by `crates/engine/tests/show.rs` but
for the last, which is a reading of the format:

- **Black.** While the stage is black, `next`, `prev`, `next_frame` and
  `prev_frame` only lift it, onto the same picture (`Moved::Lifted`);
  nothing moves on behind the black, and a video ending behind it doesn't
  move the plan on. `goto_frame` lifts it onto the frame chosen.
- **Back to the plan** puts back exactly the return point: the step, the
  frame, and the point on the timeline, with audio or video **paused**
  there for the operator to play on. (The Show mode design, outside this
  repo, chose to play on from where it was, its decision E4; paused is the
  coordinator's choice here, for the owner to confirm. In the log,
  `BackToPlan` puts the return point back as it was held, playing on as
  format 1 reads it; the engine then records `Paused` and `Moved` at the
  stage's point, so the choice is in the events, not in what `BackToPlan`
  means, and flipping it is a change to `back_to_plan` alone.) Where the stage had been cleared before the detour, the
  return point is an empty stage at that step, and that is what comes back:
  the operator chose it, and the next press goes on from there. A detour
  from a detour goes back to the plan, never to the first detour. Before
  a detour, a playhead the stage reports a second or more from the show's
  own clock is recorded (`Moved`), so the way back holds the stage's point.
- **Undo a take** (`undo_take`, `undo_take_label`) puts back what was on
  before the latest take, as it was then (`Show::before_last_take`), and
  is itself a take, from the history: undoing again puts back what it
  took off. An emptied stage (`Cleared`), put back by an undo or not,
  has nothing before it to put back: after it there is nothing to undo.
  Put back for a step an edit removed since, it is off the plan. There is
  no second history: the show's takes are it. The plan's own undo is
  apart.
- **Enter on a search result** (`on_enter`): shown at once where no plan
  someone made runs, or the step is a slot for searching
  (`Action::Live`); lined up for a second Enter while a made plan runs.
- **A service with no plan** (`start_show_without_plan`, Show with no plan in the app)
  grows one: its show starts with an empty, unnamed plan, and each thing
  taken off a step is recorded as an `Edited` command inserting a step for
  it after the current one, then a `Took` for that step (taken again
  while its step is current, it is the same step). So the copy is a real
  plan, walked and saved as any other; a service started with
  `start_show` on an empty prepared plan grows the same way. `Show::new`
  with no plan at all
  stays for an idle show and for format 1, and refuses edits
  (`Refused::NoPlan`); a service always has one.
- **Steps in the copy.** The fold doesn't check that a `Reached` or a
  `Took` names a step of the copy: a format 1 log may name a step an edit
  later removed, and must go on reading. The engine only ever names a step
  of the copy. Where an edit removes a step the show names (its place or
  its way back), the step left before it stands for it
  (`Plan::kept_before`, kept in `Run`). The rule is applied one edit
  command at a time, as the log has them, so a restart that reads the
  plans the log's edits made finds the same step (`move_on`): what stood
  for it before a command moves on when that command removes it too. The
  service is `Reached` there, or a detour goes back there,
  shown fresh as the plan has it. With no step left before it, the walk
  is back before the start, and the next press shows the first step
  left. Outside a service the plan as prepared walks the same way.
- **A picture under a sound.** The show's place is what is on program:
  with a sound playing over a picture, the sound. Slides turned on the
  picture under it are not in the log, so a pick-up after a crash puts the
  sound back and not the picture's page.
- **Timeline points in milliseconds.** A `Position::Media` point, and a
  length, are written in whole milliseconds. A point cut to the
  millisecond is under a millisecond early, which no one sees or hears;
  a point held at the very end of a length can read a fraction of a
  millisecond short of it, which only makes it not yet ended, as it
  wasn't. Nothing needs finer.

### YouTube's player (`crates/web`, `crates/web-protocol`)

YouTube's terms allow its own player and nothing else, so a YouTube video
plays in it by default: `lantern-web`, a program of its own beside
`lantern`, shows the IFrame Player API in a web view (wry: WebKitGTK on
Linux, WebView2 on Windows), in a borderless full-screen window over the
stage. A program, not a widget: iced draws the stage itself, and a web view
inside its window doesn't work on Wayland, nor could iced's fades or
blackout be drawn over it.

- The app starts it the first time such a video plays
  (`app::web_player`), writes `Command`s to its stdin and reads `Event`s
  from its stdout, one JSON line each (`lantern-web-protocol`, which both
  depend on, so the app doesn't link WebKitGTK). When its stdin closes it
  quits.
- It serves its page from a loopback port, not a file: YouTube's player
  needs the page's address (the HTTP Referer) and refuses without it.
- The stage (`app::stage`) drives it from the same places it drives a
  video player: load and show on install, play and pause, seek, volume
  and opacity (fades and blackout happen in the page, over black), and it
  takes position, length, end and errors back as the engine's reports.
- It shows only while the stage window is open, on the stage's screen (a
  point on it: on Wayland the window system's screen names aren't the
  outputs'), and hides at a video's end, so YouTube's end screen isn't
  shown. Under it the stage draws the video's still, which the dashboard
  and the phone see.
- yt-dlp is only used when the operator chose it (`config::YoutubeMode`):
  `stage::route` decides, per video, between YouTube's player and yt-dlp,
  with the other as the fallback the mode names.

### The desktop app (`crates/app`)

`lantern-app` builds the `lantern` binary, an [iced](https://iced.rs)
program with two windows: the operator's **dashboard** and the audience's
**stage**. It is the only crate that knows every source, and it holds the
policy the engine leaves out: which sources to register and how (a source
per configured folder and Bible), the config file (`config.rs`), watching
the folders (`watch.rs`), thumbnails (`thumbs.rs`), and the YouTube route
(`youtube.rs`, `web_player.rs`).

- The **dashboard** (`dashboard.rs` and its panels: library, plan, notes,
  settings) is the operator's view. It searches, edits the plan, and calls
  the engine's operator methods.
- The **stage** (`stage.rs`) subscribes to the engine's `StageFeed` and
  draws what is on program, then tells the engine what it learned with
  `report`. Drawing is its job and not the engine's, as in the non-goals.
  What it cuts to is ready before the cut. The plan's pictures and the
  next step are loaded ahead. A PDF's or a deck's pages are decoded
  around the one on stage, and the first page of one coming up next
  (`output/pages.rs`). The stage window puts those pages and the
  pictures that may go on next on its graphics card ahead, through
  iced's upload thread (`output/resident.rs`), so it draws them in the
  frame they are cut to; a layout's second picture isn't covered yet.
  Nothing is uploaded on the app's own thread, which would freeze every
  window. What was on stays on until the page turned to is decoded
  (`output/pages.rs`). The latest page turned to wins: one page at a time
  is decoded for the stage, so a held key goes as fast as one decode to
  where it is let go, and pages passed over meanwhile never go on. What
  was on stays on too while a still goes onto the card, for at most half
  a second from the last turn (`output/still.rs`). In a layout, only a
  still of the same scene stays on. The dashboard's miniature of a layout
  draws its stills the same way, with nothing put on its card ahead.
- Controls that float over moving content (the "Back to now" pill,
  popovers, hints, a preview still's label) sit on glass that reads the
  frame drawn under them (ADR 12); a lower third's band is glass over
  the picture it is set on.
- It starts the phone remote (`phone.rs`) and the YouTube player (`lantern-web`) and carries out
  what they send as it would a key press.
- Show mode always runs a show, of a plan or of none, kept in
  `<data>/lantern/shows/`; Lantern opens in Show. At start, the newest that
  never ended is taken up again, waiting to be picked up. Where a newer
  version's show that may not have ended comes first, none is taken up,
  and the log says why. When none is taken up, a show with no plan
  begins. What has
  been used, for the fill, is read from the shows (and from the `usage`
  file older versions wrote, which is no longer written).

The app's modules are many and small; read `crates/app/src/main.rs` for
the list. [docs/DESIGN.md](docs/DESIGN.md) says how the screens look, and
the [operator guide](docs/GUIDE.md) how they are used.

### The phone remote (`crates/remote`)

`lantern-remote` is a small HTTP server for a phone on the same network (or
a Tailscale one, so it listens on IPv6 too). It is hand-rolled on
`std::net`, with no async runtime, and knows nothing of the engine: the app
publishes a `Snapshot` of what there is to show and receives `Command`s,
which it carries out as if a key had been pressed.

| Route | Does |
|---|---|
| `GET /` | the static phone page (`page.html`, embedded); open to anyone, but only a page |
| `GET /events?t=…` | the snapshot as server-sent events, again on every change |
| `POST /do?t=…` | one `Command` as JSON (`next`, `go`, `volume`...); anything else is a 400 |
| `GET /stage.jpg?t=…` | a picture of the stage, made only while a phone keeps asking |
| `GET /thumb.jpg?t=…&id=…` | a result's picture |

Everything but the page needs the **token**, which the phone gets in the
address it was given (a QR code in the app's settings). It is not a login:
anyone with the address can drive the stage. Control stays with one operator.

## Threading model

- `Engine` is `Send + Sync`. Share one `Arc<Engine>` across the UI.
- State lives behind `Mutex`/`RwLock`. Critical sections are short and never
  do I/O, but for the show's: recording an event writes and flushes its
  line under the `run` lock, so the log is never behind what was done.
  That is one flush to disk per press, and while something plays one per
  `BEAT` (5 s) from `report`, on the thread that calls it, with `stage`
  held too. How long that flush takes is measured in #402.
  The lock order is `run` before `stage`; `Engine::operate` and
  `Engine::report` take both, in that order.
- `save_plan` copies the plan under the lock and writes it after letting
  go, so a stage window's report never waits behind a save.
- Stage events go out on std `mpsc` channels. A UI thread that can't block
  moves the feed's receiver to a small thread of its own.
- Blocking work happens only in `Source::scan` (during reindex, on scoped
  threads) and `Source::search` (one thread per live source per search).
- Sources are **synchronous** on purpose (see decisions below). A source that
  needs HTTP can use a blocking client. It already runs on its own thread.

## Design decisions

These are short ADRs. Add new ones at the end.

1. **Libraries, not services, except at the edge.** The original sketch had
   `orchestrator`, `searcher` and `showman` as separate binaries. They are
   now in-process crates: a desktop app gains nothing from IPC between its
   own parts, and loses latency and simplicity. The names stayed. Two things
   do cross a process or network boundary, because something outside the
   process forces it: `lantern-web` is a program of its own, speaking
   `lantern-web-protocol` as JSON lines on stdin and stdout, because a web
   view can't live inside iced's window on Wayland and the app shouldn't
   link WebKitGTK; and `lantern-remote` speaks HTTP, because a phone is on
   the other end. Both are edges: the engine, searcher, orchestrator and
   showman still call each other as plain functions, and neither edge crate
   depends on the engine.
2. **Synchronous sources, threads for concurrency.** Async would force a
   runtime choice on every extension and on the UI. Searches fan out to at
   most a handful of sources, so a thread each is cheap and keeps the trait
   object-safe and simple. This can be revisited if a source needs streaming
   results.
3. **Own index instead of a search engine.** Tantivy and similar crates are
   built for millions of documents on disk. Our corpus is small and lives in
   memory. A ~300-line index that folds Spanish accents and handles
   as-you-type prefixes is faster to start, easier to tune and has no
   on-disk state to corrupt.
4. **Resources are snapshots.** Plans embed full resources instead of ids,
   so a plan opened on another machine, or after a reindex, still has
   everything it needs.
5. **Kind is about presentation, not origin.** This keeps the stage
   independent of sources. A new source never requires stage changes unless
   it introduces a genuinely new way of presenting something.
6. **The stage is a state machine with events.** The engine never knows
   about windows. Any number of outputs can subscribe, which leaves room for
   multiple outputs later.
7. **Accent folding maps `ñ` to `n`.** Search is forgiving by design. A rare
   false positive (`año`/`ano`) is better than missing *Canción* when
   someone types `cancion`.
8. **Renderers report facts about one scene, by id.** The stage window
   knows what the engine can't: a PDF's page count, a video's length, that
   it reached the end, or that it can't play a link. It says so with a
   `MediaReport` tagged with the scene's `SceneId`, and it is the authority
   on how the scene is presented. A late report finds its scene or nothing.
   The engine never encodes what a renderer can play, which keeps ADR 6.
9. **Stage state changes only by applying events.** `StageState::apply` is
   the only code that writes the Showman's state, and every window keeps its
   copy with the same function. `subscribe()` hands out the snapshot and the
   receiver together. So a copy can't drift from the original.
10. **The engine is the only door to its stage, and logging is derived.**
    `with_stage` used to hand out the whole `Showman`, which skipped the log.
    Now each control is an engine method, and `operate` records in the show
    whatever changed on stage. A new method can't forget to record.
11. **A service is a log, and its plan is a copy.** What happens during a
    service is appended to its `Show` as it happens, and the run is folded
    from that log, never kept beside it (except loop rounds, the draw
    seed and the undo of mid-service edits, which `Session` keeps and a
    crash loses). Edits made during the service change the show's copy of
    the plan, so the plan's file never changes by being run. Whether to
    keep the copy's changes is the operator's answer, and it is in the log
    too: `Kept { into }` (the plan file it was written to) or `LetGo`, the
    one kind a show takes after `Ended`. A show waits for an answer while
    it has ended and its copy differs from what the last answer, or the
    start, left (`Show::waits_for_answer`), so `ShowStore::waiting` lists
    every show still to ask about, through crashes and restarts, and the
    app keeps no ask of its own. Each `Edited` holds its `PlanCommand` and the
    whole copy the command made, and reading a log takes that copy without
    running the command. So what a log means never depends on what commands
    do (to spans, joins, drawn orders, sections): that can change without
    a new format, and an old log keeps the copies it made. A full plan per
    edit is fine, as plans are small and mid-service edits rare. A change to
    how a `ShowEvent` or a `PlanCommand` is written raises
    `SHOW_FORMAT_VERSION`. That includes the steps and resources they hold:
    those are written as the plan's file and the resource crate write them,
    with no version of their own. The plans in a log (its header's and each
    edit's) are read as a plan file is, upgraded by the plan's own
    `schema_version` and settled, so a change to what settling keeps
    changes old plan files and old logs alike. Format 1 may still change in
    place until the first release whose app records shows (#396), and is
    frozen from then on; the answers were added to it that way. A format 1 log with every kind of event
    and edit (`show/v1.jsonl`) must go on reading as it did; what commands
    do is pinned by the plan's own tests (`plan/tests/edit_run.rs`), whose
    expected plans are written again when a rule changes on purpose. Times
    are kept as finely as the platform's clock holds: Windows drops digits
    under 100 ns, which no fold notices.
12. **Liquid glass reads the frame, through a patched iced renderer.** Glass
    over the screen (`lantern-ui`'s `widgets/glass.rs`, `Glass::screen`)
    copies the part of the frame already drawn under it, blurs it and
    draws over it, in a shader primitive's `render`. iced_wgpu 0.14 makes
    the window's surface with `RENDER_ATTACHMENT` only, so nothing can be
    copied from it. `vendor/iced_wgpu` is iced_wgpu 0.14.0 with one marked
    change in `src/window/compositor.rs`: the surface also asks for
    `COPY_SRC` where the platform offers it. The root `Cargo.toml` puts it
    in place of the published crate with `[patch.crates-io]`. Every iced
    upgrade carries the patch to the new version, or drops it once iced
    asks for `COPY_SRC` itself or gives primitives the frame to read; a
    patch that no longer matches the version in use is only a cargo
    warning, and the glass would then lay itself over its tint, solid,
    everywhere. Where `COPY_SRC` isn't offered it does the same: what is
    on the glass reads as on a card. The renderer iced falls back to
    without a GPU (tiny-skia) draws no shader at all, so there the
    controls on glass have nothing under them. Glass over a picture it is
    handed (`Glass::new`, the stage's lower third) needs none of this.

## Using the engine on its own

The engine is the part of Lantern a UI embeds: sources, search, plans and
the stage model, with no window of its own. The desktop app is one front
end for it; see the [operator guide](docs/GUIDE.md) for that.

### Try the engine alone

```sh
cargo test --workspace --exclude lantern-app  # the app's tests: CONTRIBUTING.md, "Running Lantern off your desktop"
cargo run -p lantern-engine --example demo -- ~/Music ~/Videos ~/Pictures
cargo run -p lantern-engine --example demo -- --bible es:sources/bible/fixtures/sample.tsv ~/Music
```

The demo is a small terminal "dashboard". A background thread acts as the
stage window and prints what the audience would see. Type a word to search,
paste a YouTube link, or type a reference like `jn 3 16-17`. Then try
`:pre 0`, `:take`, `:add 0`, `:n`, `:plan`, or `:help` for everything else.

#### Bible translations

No translation text is bundled, because most modern translations are
copyrighted. Use a file you're allowed to use: Reina-Valera 1909 and the King
James Version are public domain. The source reads a JSON layout (an array of
66 books, each with `chapters`) and a simple TSV (`book⇥chapter⇥verse⇥text`).
See the `lantern-source-bible` crate docs. `sources/bible/fixtures/sample.tsv`
has a handful of verses to play with.

### Embedding it

```rust
use std::sync::Arc;
use lantern_engine::{Engine, Query, SourceId};
use lantern_source_local::{Folder, LocalSource};

let engine = Arc::new(Engine::new());
engine.add_source(
    LocalSource::new(SourceId::new("local")?, "Media")
        .with_folder(Folder::new("/media/church/Videos"))
        .with_folder(Folder::new("/media/church/Music").labeled("Música")),
)?;
engine.reindex();

let feed = engine.subscribe(); // the stage window starts from feed.state

let hits = engine.search_index(&Query::new("cancion"));
engine.preview(hits[0].resource.clone()); // operator checks it
engine.take();                            // audience sees it
engine.next();                            // next stanza or next step
```

## Writing a new source

1. Create `sources/<name>/` with a crate named `lantern-source-<name>`
   that depends only on `lantern-resource` (plus whatever it needs).
2. Implement `Source`. Pick `Capabilities::INDEXED`, `LIVE`, or both, or
   `ON_REQUEST` for a slow or metered live source. Return its `bangs()` if
   the operator should be able to search it alone.
3. Build ids with `ResourceId::new(self.id(), key)` and a stable key:
   short, on one line, not the content (hash it if the content is all
   there is).
4. Choose the `Kind` by *how it should be presented*. Put source-specific
   data in `meta` and document the keys in the crate docs.
5. For live sources, return `Ok(vec![])` quickly for queries that aren't
   meant for you. Return `SourceError::Unavailable` when offline or not
   configured.
6. Add unit tests that need no network. Put network tests behind
   `#[ignore]`.

## Glossary

The words the code, the docs and the issues use, with the old names still found in issues
and the changelog.

- **Operator**: the person running the screen. **The room**: the audience.
- **Dashboard**: the operator's window. **Stage**: the audience's fullscreen window, on the
  projector.
- **Program** and **preview**: what the room sees, and what the operator has lined up. To
  **take** moves the preview to program; to **line up** puts something in the preview, for a
  second Enter to show.
- **Resource**: anything that can go on stage. A **source** finds resources; a **bang** (`!b`,
  `!yt`) searches one source.
- **Plan**: an ordered list of steps made ahead; a **template** is a plan new ones start from.
  A **step** shows something, is a **live slot** (filled by a search on the spot), goes black
  or is a note. A **section** is a heading over steps, with a time budget. **Standby** (the
  shelf) holds things kept ready outside the plan's order.
- **Plan mode** and **Show mode**: Plan makes plans and puts nothing on the projector; Show
  is in front of people. **Run** and **Live** were two modes for that until #423 made them
  one, Show: Run for a plan, Live for looking things up.
- **Show**, or **service**: one performance, kept as the append-only log it is folded from
  (ADR 11). Show mode always runs one, of a plan or of none. **Pick up**: put back what was on
  after a crash cut a show short.
- **`Run`** (in the engine): the plan as prepared, its show, and the **session** that walks it,
  which keeps the place, loop rounds, the seed of drawn orders and undo.
- **The spine**: Show mode's screen since #424, the plan down the middle with what is on, what
  the next press does and the way back.
- **Next press**: what PgDn, Space or a clicker does next. **Going on by itself**: a step joined
  to the next moves on when its time is up or what it plays has ended.
- **Detour**: something shown off the plan. **Back to the plan** returns to where the plan was
  left, frame and point included.
- **Blackout**: the stage black, without forgetting what is on. **Clear**: what is on taken off.
- **Scene**: one thing on stage, with an id of its own. A **frame** is one of its slides, pages,
  verses or stanzas.
- **Look**: the stage's background and how its text is set. **Layout**: what is seen and where:
  alone, beside a second thing, or over a band across its foot (a **lower third**).
- **Rehearse**: walk a plan or a section on a clock of its own, with nothing on the projector.
  **Fill**: let Lantern choose things to fill a section's time or count.

## Future work

Planned features are in the [roadmap](docs/ROADMAP.md). What the design
left open:

- ~~**Folder watching**~~ — done. `crates/app/src/watch.rs` scans a
  folder's source again once the folder has been quiet for a moment.
- ~~**Configuration**~~ — done. `crates/app/src/config.rs` reads a TOML file
  listing the folders, the Bibles and the settings.
- **Cancellation**: pass a cancellation token to `Source::search` so
  superseded searches stop early instead of being ignored.
- **Multiple outputs**: named outputs (main stage, stage display for
  musicians showing the next stanza, livestream overlay) with their own
  program and blackout.
- **Thumbnails and durations**: partly done. Once the library is indexed,
  the app warms its files' thumbnails (`thumbs.rs`, kept on disk by path
  and change time) and media lengths (`lengths.rs`) on background threads,
  behind what a view waits on (`library/queue.rs`), and the stage reports
  a video's duration. Still open: doing it in the sources, so a result
  carries both before it is shown.
