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
- **Local.** The engine is an in-process library, and the app needs no
  account and no service elsewhere. The two small HTTP servers beside the
  engine (local media and YouTube's player page for the app's own windows,
  and the optional phone remote) run inside the app, and the engine knows
  neither (ADRs 1, 14 and 15).

**Non-goals (for now)**

- Rendering. The engine decides *what* is on stage. Drawing it (decoding
  video, rasterizing PDFs, embedding YouTube) is the UI's job.
- Multi-operator control. One operator drives, on the computer that has the
  stage and the show's log; the phones paired with it are remotes, each
  named and removable, and by the owner's decision of 2027-01-01 (#690) each
  with what it may do: the whole remote, or only next and previous.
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

Dependency graph (arrows point to dependencies; all 14 workspace members
are here):

```
app (lantern) ──▶ engine ──┬──▶ searcher ─────────┐
   │                       ├──▶ orchestrator ──┐  │   (orchestrator also ──▶ showman)
   │                       └──▶ showman ───────┴──┴──▶ resource
   │
   ├──▶ remote       (depends on no lantern crate)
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
The windows' pages are in `ui/`, a Svelte package and not a workspace member:
its build is embedded in the app, which it reaches only over IPC.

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
- `Section { budget, auto_advance, loop_mode, shuffle }`: a heading, with an
  optional time budget, and how its steps run: on by themselves, round again
  (a number of times or for ever), in a new order each round.

A plan is one flat list. A section holds the steps after it, up to the next
section, and sections don't nest. A step's `goes_on` says whether it moves on
by itself, once its time is up or what it plays has ended, or waits for the
operator. Plans serialize to JSON.

A **`Session`** walks a plan. Its cursor is a `StepId`, not an index,
so the plan can be edited mid-event (add a song, reorder) without losing your
place. It keeps what a walk needs beside the plan: the time of day and the
plan's undo history, 50 steps deep, with redo and a label for each edit. A
walk outside a service keeps its place in it. A service keeps its place in
its `Show`: the engine stands its session at the show's step before each move
(`Session::stand_at`) and has it follow the show's copy of the plan
(`Session::follow_plan`).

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
after a header naming when it started, a snapshot of the plan it ran and what was
on stage then (`Opening`; a log without it started on an empty stage). What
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
Not in the log: the undo of edits made during the service, which `Session`
keeps, so a crash loses it. The three are kept apart:

- **`Plan`**: what was prepared. Its file changes only when the plan is
  edited as a plan, never by running it.
- **`Show`**: what happened while it ran. Mid-service edits go into the show's
  copy, not the plan's file, and nothing the run did is written into the plan.
- **`Session`**: the walker. In a service it walks the show's copy from
  the show's place, and keeps only what the log doesn't: undo.

A `ShowStore` keeps each show as `<folder>/<id>.jsonl` (the app uses
`<data>/lantern/shows/`): the header line, then one
line per event. A **`Recording`**, which `create` and `resume` return, is the
only way an event reaches the file: it writes the line and flushes it to disk,
then folds the event in, so the show in memory and its file never disagree,
and each event is kept as its line reads back. It holds a lock on
`<id>.lock` beside the file, so two Lanterns never record one show. The id is
the start time in UTC, so names sort by time. Reading passes over a cut-off or
garbled line and reports it, so a crash mid-write loses at most the event
being written; `latest_unfinished` finds the show to recover after a crash,
the newest without an `Ended` that something was done in, and stops at a show
that may be the one and that a newer version wrote (`ShowError::Newer`: its
log, or a plan in it, the header's or an edit's, is in a newer `Format`) or
whose header's plan is damaged (`ShowError::DamagedPlan`), so it never offers
an older show in its place. Where a newer show ended, the search stops there
all the same but finds none, as the one it can't read isn't the last. Where
only a plan can't be read, the refusal holds what is read without it, and the
`ReadReport` of what isn't: an edit whose plan is newer is missing, and where
the header's plan can't be read, so are the plan's path, every edit and every
answer. `Ended` and the takes are still read, so one that ended is passed over;
a log in a newer format may not have ended, for all this version can read. A
file that can't be read as a show at all is passed over and returned in
`Unfinished::skipped`, unless a newer show ended. `resume` cuts a torn last
line away before recording on. A last line that lost only its newline, the
header included, is whole: it is read, and `resume` gives it its newline back.
`answer` appends the operator's answer about the copy's changes to a show no
recording holds.

One reader reads a show's log, and what it couldn't read comes back typed
with the show's id, a file that can't be opened included
(`ShowError::Unreadable`). **(check)**, in part: a `ReadReport` returned
can't be ignored by accident (`#[must_use]`, and CI denies warnings); one
bound to `_`, or a second reader, is for review.

`ShowStore::latest_unfinished` alone decides which show is offered after a
crash, from what each log holds: no exit path tidies up for it, no caller
chooses again, and the files it couldn't read it returns. **(check)**, in part:
`crates/orchestrator/src/show/tests.rs` pins the choice and what is returned;
a caller that chooses again is for review.

A session counts its plan's changes (`Session::revision`, and
`Engine::plan_revision`), so a caller can tell the plan is as it was without
copying it.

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
  guesses the shape from the resource (`Media::guess`; a page opened out of
  its file is one frame), and the stage window corrects it.
  Rule: `Media::Frames` state is private behind `Scene`'s queries
  (`position`, `has_frame`, `uncounted`, `timed_frames`), and only this crate
  turns a frame. **(check)**, in part: Rust's visibility keeps the fields
  private and the turning here. That a reader asks `timed_frames` or
  `has_frame`, rather than work it out from `count()`, is for review. Every
  screen writes the page as `Frames::label` does (`2 / 5`). What comes up
  next isn't on stage yet, so a document is `Media::guess`'s until its pages
  are rendered, then counted from them, or failed if they can't be.
- **Playback**: timed media waits *paused* in the preview and plays as it
  goes on program. Only the stage can report `Ended`. From there, play
  replays from the start and a seek returns to paused.
- **Reports**: a renderer sends a `MediaReport` about one scene, by id: a
  page count, a timeline, a position, the end, or a failure. A report for a
  scene that has left the stage is ignored. Inline text ignores `Frames` and
  `Timeline` reports, because the Showman splits it into frames itself.
- **What fits a slide**: `text_slides` decides it, from the text, its layouts
  and the look, for all that is on stage, lined up or coming up: the count and
  each slide's words. The plan's length guess asks it with the usual look, not
  the step's. Plan mode's monitor doesn't ask it: it follows a draft, and
  splits at blank lines alone (`slidesOf`, #481). It estimates widths, because
  the fonts are the web page's, so the page has the last word on size, never
  on the count: it sets a slide that still doesn't fit below the smallest
  size, as DESIGN's **Text** says. Its boxes are `TextStage.svelte`'s, and the
  two change together.
- **A place in a text**: a text is split as it goes on stage, for the look it
  goes on in, and its scene keeps those slides (`Scene::slides`) while it is
  there: a look that changes under it restyles the words and never moves them.
  A slide's number is a place only among those slides, and the show's log has
  only the number. So what puts a text back (Undo, back to the plan, Pick up)
  splits it again in the look it went on in, which gives the same slides. The
  show folds whose look that was from its log (`Spot::look`): the step it was
  at when the text was taken, or what an Undo passes on. For what another show
  left on, the engine remembers the look, and after a restart takes the usual
  one.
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
  `next()` again during the fade goes on at once.
- A step goes on by itself, its time up or its own sound or video ended,
  only through `go_on_by_itself` (guarded by `may_go_on`), which does
  nothing while the stage is black, a show waits to be picked up, or the
  show is on a detour. `report` runs the same guarded step under the locks
  it holds. Where the step fades out first, `faded` is the second half of the
  move, as of the operator's `next()`, and does nothing while the stage is
  black: it is said again until the black lifts. **(check)**, in part:
  `crates/engine/tests/show.rs` and `fades.rs` hold the step each way, but
  nothing checks the "only through".
- Going on by itself turns pages as `next()` does, except that a document
  whose pages the stage hasn't counted yet is one page, the one its time was
  given to, so the plan never turns by itself to a page that may not be
  there. After the last page, the front of the queue, which the app passes
  in, goes on ahead of the plan's next step.
- `preview` / `take` / `show_now` handle off-plan content.
- `clear`, `clear_preview`, `set_blackout`, `toggle_blackout`,
  `goto_frame`, `next_frame`, `prev_frame`, `play`, `pause`,
  `toggle_playback` and `seek` are the other operator controls.
- `on_detour()` is the only answer to whether the show is off the plan,
  and it is no while a show waits to be picked up. The dashboard's
  `show_state` lays two exceptions over it: under the cover it reads
  covered, and something taken from the queue reads on air. `off_plan`,
  the half that looks at the stage, is private to the engine **(check)**:
  Rust's visibility. `show_id()` and `return_point()` stay public, so
  review sees to it that no reader works the answer out from them again.
- The stage's look and the layout of what is seen follow the plan: the
  look is the current step's (`Plan::look_at` over `set_default_look`),
  and the layout is the current step's while the stage shows what that
  step puts on. Both are kept after every operator action and plan edit.
  A plan loaded while something is on leaves that look until something
  else goes on. `look_with(step)` is the look the stage will have with that
  step on, which the preview monitor draws with.
- `step_of(scene)` is the step what is on stage is shown for, still so
  under a live slot or a note, which leave it on. The screens name it by it.
- `place_of(step)` is the only answer to where the service is against a
  step: done, skipped (jumped over, never reached), current or ahead.
- `report(id, report)` is how a stage window tells the engine what it
  learned about a scene.
- `stage()` returns a snapshot, and `subscribe()` returns a `StageFeed`.

Every operator method that puts something on program, takes it off, changes
how it plays or steps through the plan runs through one private function,
`operate` (`operate_on` where the locks are held already). The doc of
`operate_on` says what can move the place without it. `preview`, `preview_at`
and `clear_preview` don't go through it either: the preview is neither on
stage nor in the log, so a show that waits to be picked up still waits. `operate`
takes the locks in order, notes what the stage held, runs the action, and
records in the show what changed (`Run::derive`): a new scene on program is
a `Took` (from the plan, a search or the history), an emptied stage
`Cleared`, a new step `Reached`, a turned slide or a sought point `Moved`,
play and pause, black. `Moved` also says where the stage was found to be,
which no operator did: a playing timeline's point every `BEAT`, a playhead
that drifted from the show's clock, a page past the end once the pages are
counted, and on a restart. A renderer's report of a timeline, of its end or
of such a count is recorded by `report`. Nothing is recorded
beside the show.

#### A service

Outside a service the engine runs the plan as prepared, with an idle show
kept in memory only, so looking at things leaves no trace.
`start_show(file)` starts a service of the plan as prepared:

- Its show is created in the store, with a copy of the plan. Edits during
  it are explicit `PlanCommand`s on the copy, recorded as `Edited` events.
  What no command changes (the look, the standby shelf, folders, Bibles)
  waits until the service ends. The plan as prepared, and its file, stay as
  they were before the service; whether to keep the copy's changes is the
  operator's answer, recorded with `answer_show` (during the service for a
  grown plan kept, else after its end, in its file). `plan_revision` counts the plan that
  runs; `prepared_revision` and `plan_and_revision` the prepared one, which
  is what is saved.
- A change the show refuses is returned to whoever asked for it, never kept
  aside. **(check)**, in part: a `Refused` returned can't be ignored by
  accident (`Result` is must-use and CI denies warnings); that a method
  returns it is for review.
- Where it is, the way back, when each step was reached and the clock
  come from the show. A file that can't be written stops being written,
  and the service goes on in memory (`show_trouble`). What the stage already
  did and the log can't hold has nobody to be returned to: `show_trouble` says it.
- Folding a show's log gives what is on program, from its first line and after
  every press or report, but for three cases: a `Failed` report, which the log
  leaves out so a pick-up returns to the page it was on; between `resume_show`
  and `pick_up`, while the stage is still empty; and a resource the log can't
  hold (`show_trouble`). **(check)**, in part: `crates/engine/tests/show.rs`
  compares `place()` with `stage()` after the calls it wraps in `logged`:
  `start_show`, `next`, `show_now`, `goto_frame`, `play`, `pause`, `seek`,
  `set_blackout`, `clear`, `back_to_plan`, `undo_take`, `pick_up` and a page
  count's report. Any other press or report is for review. An idle show, kept
  nowhere, starts empty.
- `end_show` records `Ended`.
- `unfinished_show` and `resume_show` take up a service a crash cut short;
  `unfinished_show` passes on what `ShowStore::latest_unfinished` decided,
  its refusals and the files it couldn't read included,
  and `resume_show` returns what of the log couldn't be read.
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
  took off. Before the first take that is what the show started over.
  Going back to the plan is undone too, to the detour it left. Taking what
  is on already, the same thing at the same frame with no timeline, leaves
  what undo puts back as it was: the room saw no change. An emptied stage
  (`Cleared`), put back by an undo or not, has nothing before it to put
  back: after it there is nothing to undo.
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

### The desktop app (`crates/app`, `ui/`)

`lantern-app` builds the `lantern` binary, a [Tauri v2](https://tauri.app)
program with two webview windows: the operator's **dashboard** and the
audience's **stage**. Rust holds the state and the rules; the windows' pages,
written in Svelte 5 under `ui/`, draw what they are sent and send back what
the operator did (ADR 12). It is the only crate that knows every source, and
it holds the policy the engine leaves out.

| Module | Holds |
|---|---|
| `state.rs` | `AppState`: the mode, the queue, the cover, the open plan's file, the sources, the windows, and what the phone's commands do. Every change ends in `refresh` |
| `ipc.rs`, `commands.rs` | the types that cross to the windows, and the commands they may call (ADR 13) |
| `snapshot.rs` | what the dashboard, the stage and the phone are shown, made from the engine's state |
| `plans.rs` | the plans' files: opened, saved and kept, never over what something else wrote there |
| `media.rs` | the loopback server for local media and YouTube's player page, PDF and deck pages, thumbnails (ADRs 14 and 15) |
| `sources.rs`, `config.rs` | which sources to register, and the config file |
| `guarded.rs` | the config's and the paired devices' files: never written over one that couldn't be read or was changed outside Lantern |
| `desktop.rs`, `remote.rs` | screens kept on, notifications held, Hyprland; the phone remote's life, its address and its devices' file |

- The **dashboard** (`ui/src/App.svelte`, `ui/src/dashboard/`) is the
  operator's view: Plan mode builds the plan, Show mode runs it.
  Only `ui/src/dashboard/keys.ts` listens for keys on the window **(check)**:
  a CI grep, and `bun test` for what each key does. It alone decides whether
  the operator is typing.
- The **stage** (`ui/src/StageApp.svelte`, `ui/src/stage/`) draws what is on
  program, or the picture under a sound, and plays its sound, with the bed and
  the background track beside it, then says what it learned (a length, a
  position, the end, a failure) about any of them with the `report_media` command. Drawing is
  its job and not the engine's, as in the non-goals. A new scene mounts
  unseen over the old one and fades in once its picture has loaded. The
  dashboard's monitors draw with the same components, scaled down, silent
  and reporting nothing.
- Lantern's own code calls the session bus, `hyprctl` and a shell only
  through `desktop.rs` **(check)**. Its libraries (tao, the webview) open the
  bus and the display themselves, so an isolated run closes both in its
  environment, which `isolated.sh` allow-lists **(check)**.
- User files are written only through `write_whole` (preserving symlinks and
  permissions), and plans only through `plans.rs` **(check)**: clippy
  `disallowed_methods` on `std::fs::rename` and on `Plan::save`, which only
  `plans.rs` and tests may call. A plain `fs::write` over a user's file, and
  a plan's JSON given to `write_whole` elsewhere, are for review.
- **PDFs and decks** are turned into one picture a page by `pdftoppm`, after
  LibreOffice for anything that isn't a PDF, on a thread of its own and kept
  in the cache. The app counts the pages for the engine once they are made.
  A step that is one page isn't counted: it shows its own page through
  `media::pages_of`, and fails, saying so, if its file no longer has it.
- **Pictures** are tried, never refused by kind: a link with no extension we
  know is a `Web` one, and may still be a picture. One whose load ends in an
  error is not drawn, and the stage that tried reports the scene as `Failed`.
  Four are not reported: one page of several, as the others may be fine; a
  layout's second item, which is named instead; one whose server never answers;
  and one that loads and draws nothing, such as half a JPEG. A monitor, Plan's
  too, tries for itself and shows its own reason, which can differ from what
  the stage got. It never reports, so with no stage open the engine and the
  phone aren't told. No monitor shows the picture under a sound.
- **YouTube** videos play in YouTube's own player, on a loopback page framed
  in the stage's (ADR 15). `yt-dlp` is only ever used to search, and only when the operator
  chose it (`YoutubeMode`).
- Lantern opens in **Plan**, on the plan file changed last, or the one a show
  nothing was done in started with since (`Unfinished::empty`). Show mode
  always runs a show, of a plan or of none, kept in `<data>/lantern/shows/`;
  going back to Plan ends it. Where `ShowStore::latest_unfinished` offers a
  show, Lantern opens in Show instead, with that one waiting to be picked up.
  What it refused or couldn't read is told in the dashboard until dismissed
  (`AppSnapshot::recovery_notices`).
- At a show's end the app doesn't ask about changes the plan's file doesn't
  have: it says so, and names the show's log, which holds them.

[docs/DESIGN.md](docs/DESIGN.md) says how the screens look, and the
[operator guide](docs/GUIDE.md) how they are used.

### The phone remote (`crates/remote`)

`lantern-remote` is a small HTTP server for a phone on the same network (or
a Tailscale one, so it listens on IPv6 too). It is hand-rolled on
`std::net`, with no async runtime, and knows nothing of the engine: the app
publishes a `Snapshot` of what there is to show and receives `Command`s,
which it carries out as if a key had been pressed.

| Route | Does |
|---|---|
| `GET /` | the static phone page (`src/page/`, embedded), with `/page.css` and `/page.js`; open to anyone, but only a page |
| `POST /pair` | a pairing code and a name as JSON, answered with the `Device` the phone now is: its id, name and token. A code used or replaced is a 403, a name another device has a 409, and an empty name, one over 40 characters or bad JSON a 400 |
| `GET /events?t=…` | the phone's role and the snapshot, in one server-sent event, again when either changes |
| `POST /do?t=…` | one `Command` as JSON (`next`, `go`, `search`...); anything else is a 400, and one the phone's role doesn't have, or that would leave its section, a 403 that says why |

The commands are few: next, previous and go to a step, play or pause, black
out, clear, back to the plan, search, and show, line up or add a result.

Everything but the page and `POST /pair` needs a **token**, and each phone has
its own. The QR code in the dashboard's status menu is an address with a
**pairing code** (`/?pair=…`). The page opened from it asks for the device's
name, trades both for a token, and keeps it in the browser and in its own
address. A code pairs one phone, and is replaced once it has, by **New code**,
when a device is removed (it may have seen the code), and each time Lantern
starts. Replacing it unpairs nobody.

`Devices` holds the paired devices and the code. The app keeps one for as long
as it runs, so turning the remote off and on changes neither, and writes the
devices to `remote-devices.json` in the data folder before a phone is told it
is paired. `Server::remove` takes a device off: its token is refused from then
on (a 403), and the stream it was being sent ends. A write that failed, as on
a full disk, is tried again every 5 s until it goes through, and as Lantern
closes. A file that couldn't be read at start, or was changed outside Lantern
since, is never written over (`GuardedFile`), and that isn't tried again every
5 s: it takes the operator to put it right. A token is not a login: whoever has
a phone's address, once paired, is that phone.

Each device has a **`Role`**: `Owner`, the whole remote, as every phone starts
and as one kept before there were roles is read; or `Clicker`, only `next` and
`prev`, anywhere or within one section. The dashboard changes it
(`Server::set_role`), and the phone's page follows at once. Two places refuse:

- `lantern-remote` refuses a clicker any other command, before the app sees it.
- The app refuses a step out of the clicker's section (`Operator::keep_to`),
  under the `operator` lock the press then moves with. Both the step on air and
  where the press would go must be in it, so a detour, a queued item or a step
  picked elsewhere holds the clicker. Lifting the cover stays in it.

A section is named by its plan's file and its heading's step id
(`snapshot::section_lock`), which a new title doesn't change. The id alone
would name a section in every plan, since each counts its steps from 0. In
another plan the clicker is refused, never let loose.

A 403 to a command doesn't tell a refused press from a removed phone, so the
page then asks `GET /do`, as it does when its stream ends: a 403 there is only
for a phone that isn't paired, and only then does the page forget its token.

## Threading model

- `Engine` is `Send + Sync`. Share one `Arc<Engine>` across the UI.
- State lives behind `Mutex`/`RwLock`. Critical sections are short and never
  do I/O, but for the show's: recording an event writes and flushes its
  line under the `run` lock, so the log is never behind what was done.
  That is one flush to disk per press, and while something plays one per
  `BEAT` (5 s) from `report`, on the thread that calls it, with `stage`
  held too. How long that flush takes is measured in #402. Starting a show
  creates its file under `run` alone: what is on stage is read first.
  The lock order is `run` before `stage`; `Engine::operate`,
  `Engine::go_on_by_itself` and `Engine::report` take both, in that order.
  The app's own `operator` lock comes before both: every press that moves
  the show holds it, and so do `AppState::tick` and `AppState::report_media`,
  from what they read of the stage to the move they make by it. The engine
  never calls back into the app, so nothing takes it after them.
- `save_plan` copies the plan under the lock and writes it after letting
  go, so a stage window's report never waits behind a save. The app writes
  the user's files one at a time (`saving`, taken before any other lock): what
  writes one asks for its `&Saving` **(check)**, the compiler's. Keeping a show
  as a plan does the same with the operator's lock, then takes it again to
  open the plan: what the show grew meanwhile is saved first, and if the
  show or the plan open is another by then, nothing is opened.
- Stage events go out on std `mpsc` channels. A UI thread that can't block
  moves the feed's receiver to a small thread of its own.
- In the engine, blocking work happens only in `Source::scan` (during reindex,
  on scoped threads) and `Source::search` (one thread per live source per
  search), besides the show's log above.
- Sources are **synchronous** on purpose (see decisions below). A source that
  needs HTTP can use a blocking client. It already runs on its own thread.
- The app's commands run on the window system's own thread, so a slow one holds
  up the windows (#578). `pick_folder` and `pick_file` are async, and wait for
  the picker on Tauri's blocking pool. These are all the other threads the app
  runs on, each described where it is started:

  | Started by | Lives | Does |
  |---|---|---|
  | `AppState::start` | as long as the app | follows the stage's feed and redraws the windows |
  | `AppState::start` | as long as the app | `tick`, every 500 ms |
  | `AppState::apply_sources` | at start, once per settings save and once per plan opened with other folders, one at a time | registers the sources, reindexes, watches their folders |
  | `AppState::watch` | while its folders are watched | `notify`'s own: `changed_on_disk` |
  | `AppState::changed_on_disk` | once per burst of changes | scans the changed sources, 1 s later |
  | `AppState::restart_remote` | at start, and once per settings save, one at a time | stops the phone remote and starts it again |
  | `AppState::keep_devices` | from a failed write of the paired devices until one goes through or is refused, one at a time | `lantern-devices-retry`: tries that write again every 5 s |
  | `AppState::run_search` | one search, the dashboard's or the phone's | gathers its results as they come |
  | `AppState::render_pages` | one document | makes its pages; LibreOffice runs one at a time |
  | `media::start` | as long as the app | takes the loopback server's connections, each answered on a thread of its own (`MOST_ANSWERING` at most), where thumbnails are made too |
  | `desktop::bus::start` (Linux) | from the first ask on | holds the screens and notifications over the session bus |
  | `desktop::run_hook` | one hook command | waits for it to end, to log a failure |
  | `lantern-remote`'s `Server` | while the remote is on | one per address family taking connections, each answered on a thread of its own (`MAX_CONNECTIONS` at most); a phone's command runs there, and its pairing, which writes the devices' file |

## Workflows (`.github/workflows`)

- Of `ci.yml`'s jobs only `check` gates a merge, and it needs every other one
  **(check)**: `scripts/test-release.sh`. Each of its jobs is named for all it
  runs. A job whose runner may never come is not one of them: macOS runs from
  `macos.yml`, nightly and before a release.
- Every job on a runner has a timeout, in every workflow **(check)**:
  `scripts/test-release.sh`.
- A workflow name that a `workflow_run` starts on is checked in CI, so a rename
  fails there and doesn't quietly stop the work: `areas.yml` starts on
  `ci.yml`'s name, and `macos-retry.yml` on `macos.yml`'s and `release.yml`'s
  **(check)**: `scripts/test-release.sh`. Work that
  borrows another workflow's trigger also has a sweep for the runs that
  trigger misses. `macos-retry.yml` has none: the next night's run makes up for a
  nightly one it misses, and a release is rerun by hand
  (`gh run rerun <run id> --failed`).

## Design decisions

These are short ADRs. Add new ones at the end.

1. **Libraries, not services, except at the edge.** *(The YouTube edge is
   superseded by ADRs 12 and 15: `lantern-web` and its protocol are gone,
   and YouTube plays inside the stage window.)* The original sketch had
   `orchestrator`, `searcher` and `showman` as separate binaries. They are
   now in-process crates: a desktop app gains nothing from IPC between its
   own parts, and loses latency and simplicity. The names stayed. What does
   cross a boundary does so because something on the other side forces it:
   the windows' pages run in webviews (ADR 13), a webview loads media over
   HTTP (ADR 14), and `lantern-remote` speaks HTTP because a phone is on the
   other end. All are edges: the engine, searcher, orchestrator and showman
   still call each other as plain functions, and depend on none of them.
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
8. **Renderers report facts about one scene, by id.** A front end knows
   what the engine can't: a PDF's page count, a video's length, that it
   reached the end, or that it can't play a link. It says so with a
   `MediaReport` tagged with the scene's `SceneId`, and it is the authority
   on how the scene is presented. A late report finds its scene or nothing.
   The engine never encodes what a renderer can play, which keeps ADR 6.
9. **Stage state changes only by applying events.** `StageState::apply` is
   the only code that writes the Showman's state, and every window keeps its
   copy with the same function. `subscribe()` hands out the snapshot and the
   receiver together. So a copy can't drift from the original. (The desktop
   app's webviews keep no copy: Rust sends them what they show, ADR 13.)
10. **The engine is the only door to its stage, and logging is derived.**
    `with_stage` used to hand out the whole `Showman`, which skipped the log.
    Now each control is an engine method, and `operate` records in the show
    whatever changed on stage. A new method can't forget to record.
    `preview`, `preview_at` and `clear_preview` don't go through `operate`:
    the preview is neither on stage nor in the log, so a show that waits to
    be picked up still waits.
11. **A service is a log, and its plan is a copy.** What happens during a
    service is appended to its `Show` as it happens, and the run is folded
    from that log, never kept beside it (except the undo of mid-service
    edits, which `Session` keeps and a crash loses). Edits made during the
    service change the show's copy of the plan, so the plan's file never changes by being run. Whether to
    keep the copy's changes is the operator's answer, and it is in the log
    too: `Kept { into }` (the plan file it was written to) or `LetGo`, the
    one kind a show takes after `Ended`. A show waits for an answer while
    it has ended and its copy differs from what the last answer, or the
    start, left (`Show::waits_for_answer`), so its log alone says whether to
    ask, through crashes and restarts, and a front end keeps no ask of its own (the desktop app asks none since ADR 12). Each `Edited` holds its `PlanCommand` and the
    whole copy the command made, and reading a log takes that copy without
    running the command. So what a log means never depends on what commands
    do: that can change without a new format, and an old log keeps the copies
    it made. A full plan per edit is fine, as plans are small and mid-service
    edits rare. A change to how a `ShowEvent` or a `PlanCommand` is written
    raises `SHOW_FORMAT_VERSION`. That includes the steps and resources they
    hold: those are written as the plan's file and the resource crate write
    them, with no version of their own. The plans in a log (its header's and
    each edit's) are read as a plan file is, so a change to how a plan file
    is read changes old plan files and old logs alike. Format 1 may still
    change in place until the first release whose app records shows (#396),
    and is frozen from then on; the answers were added to it that way. A
    format 1 log with every kind of event and edit (`show/v1.jsonl`) must go
    on reading as it did. Times are kept as finely as the platform's clock
    holds: Windows drops digits under 100 ns, which no fold notices.
12. **The desktop shell is Tauri v2 with Svelte 5.** It replaces the iced
    windows, GStreamer, `lantern-web`, `lantern-web-protocol` and
    `lantern-ui`. Drawing text, pictures, video, blur and YouTube is what a
    webview already does; doing it in iced took a renderer, a video pipeline
    and a second program of our own. The cost: a webview on each system
    (WebKitGTK on Linux, WebView2 on Windows), whose codecs decide what
    plays, and a second language. The engine crates didn't change sides:
    they still know no window. What the old app had and this one doesn't is
    listed under *Removed* in the [changelog](CHANGELOG.md); the owner chose
    on 2026-12-25 to keep those features dropped (PR #592), and on
    2026-12-30 that a step's second item is gone for now (PR #681), so
    bringing one back is a new idea, not a bug.
13. **The windows hold no truth; IPC is the only way across.** A page calls a
    command (`commands.rs`), Rust decides and changes the state, and
    `refresh` pushes each window all it shows, only when that differs from
    what it was last sent. A page keeps what is its own (a menu open, words
    being typed) and never works out a fact Rust knows. Whole snapshots
    rather than changes, so a window that missed one, or opened late, is
    right again at the next; a playing timeline is the exception
    (`media-tick`). Each whole snapshot (`AppSnapshot` and `StagePayload`)
    has a number, and a page drops one older than what it has (`Push::seq`
    says why). `media-tick` has none: the next position report corrects it.
    `ipc.rs` and `ui/src/lib/types.ts` are the same contract written twice,
    by hand, and change together: nothing checks it yet.
14. **Local media goes over a loopback HTTP server.** WebKitGTK won't play
    video and sound from Tauri's asset protocol, nor show pictures from it
    reliably. So `media.rs` serves them on `127.0.0.1`, on a port the system
    picks, with byte ranges for seeking. A URL holds a token made new each
    run and a file's id, never its path, and only a file the app itself
    handed a window is served, so another program or web page can't ask for
    the rest of the disk. The asset protocol is left as the fallback for
    when the server can't start. Only Rust makes these URLs: a page loads a
    file from the one it was sent (a scene's, resource's or sound's `src`, a
    `thumb`, the effective look's `image`, an override's `imageUrl`, the
    logo's `url`), never from one it builds out of an id or a path. The phone
    remote is another server, on the network, and serves no media.
15. **YouTube plays inside the stage webview, on a page of its own.**
    YouTube's terms allow only its own player, which refuses a page that
    isn't on `http`, as the stage's isn't on Linux (`tauri://localhost`;
    error 153, #630); Windows uses the same page to keep YouTube's script
    out of the stage's. So `media.rs`
    serves it one (`youtube.html`), behind the run's token like local media
    (ADR 14), and the stage frames it, under the same fades, band, overlays
    and cover as anything else. Its URL says `localhost`, not `127.0.0.1`,
    where YouTube refuses many labels' music videos (error 150). They talk
    by `postMessage` (`ui/src/stage/youtube.ts`), each hearing only the
    other's window at the other's origin. It also keeps YouTube's script out
    of the stage's page,
    which can call every command the dashboard can, `save_config` and its
    shell hooks included, with no content security policy. On Linux
    (WebKitGTK) Tauri gives a frame neither its API nor the key a command
    needs. On Windows (WebView2) `wry` puts both into every frame, and Tauri
    refuses the frame's commands only because its loopback origin isn't the
    app's. So no capability may allow a loopback or YouTube origin under
    `remote`. `localhost` is also another origin than local media's
    `127.0.0.1`, but one server answers on both, to anyone with the token.
    The script sends its page's address to YouTube, so the page drops the
    token from the address first; past that we trust YouTube not to serve a
    hostile one. It loads only once a YouTube video is shown, over HTTPS,
    and no other outside script does.
    Any that would load in the stage's own page needs the stage narrowed to
    the commands it uses (`get_stage`, `report_media`) first.

## Docs and comments

- Each rule is described once, on the unit that decides it (a function's or a
  type's doc, a script's header, one section of a doc), and linked to from
  everywhere else; code is explained by the doc of a named item, not by a comment's
  position (#490). **(check)**, in part: CI's `cargo doc` fails on a broken
  intra-doc link, and `scripts/check-docs.sh` on a phrase a change retired,
  which that change adds to its list. That a rule isn't copied is for review.

## Scripts

Rules for `scripts/`, each from a root cause:

- `release-root-check.sh` states only what it looked up in that run, and looks
  it up where the fact is kept: the last release is GitHub's, not the clone's
  tags. What it couldn't ask, it says it couldn't (#586). **(check)**:
  `scripts/test-release.sh`. `release-check.sh` and `changelog-draft.sh` read
  the clone's tags instead, so they need `git fetch --tags` first.
- A script that needs a newer tool than macOS or an old Linux ships names the
  version in its header and refuses an older one before doing anything (#587).
- A check a review ran by hand to find or guard something lands as a test on
  that PR, and a stand-in for a tool refuses a call it wasn't written for
  (#582).

## Using the engine on its own

The engine is the part of Lantern a UI embeds: sources, search, plans and
the stage model, with no window of its own. The desktop app is one front
end for it; see the [operator guide](docs/GUIDE.md) for that.

### Bible translations

No translation text is bundled, because most modern translations are
copyrighted. Use a file you're allowed to use: Reina-Valera 1909 and the King
James Version are public domain. The source reads a JSON layout (an array of
66 books, each with `chapters`) and a simple TSV (`book⇥chapter⇥verse⇥text`).
See the `lantern-source-bible` crate docs. `sources/bible/fixtures/sample.tsv`
has a handful of verses to test with.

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
3. Build ids with `ResourceId::try_new(self.id(), key)` (or
   `ResourceId::for_file(self.id(), path)` for file paths) and a stable
   key: short, on one line, not the content (hash it if the content is
   all there is).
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
  or is a note. A **section** is a heading over the steps up to the next one, with an optional
  time budget. **Standby** (the shelf; the dashboard calls it **Spares**) holds things kept
  ready outside the plan's order. The Tauri app adds no live slots, black steps, notes or
  standby items: those come from older plans, and still play.
- **Plan mode** and **Show mode**: Plan makes plans and puts nothing on the projector; Show
  is in front of people. **Run** and **Live** were two modes for that until #423 made them
  one, Show: Run for a plan, Live for looking things up.
- **Show**, or **service**: one performance, kept as the append-only log it is folded from
  (ADR 11). Show mode always runs one, of a plan or of none. **Pick up**: put back what was on
  after a crash cut a show short.
- **`Run`** (in the engine): the plan as prepared, its show, and the **session** that walks it
  (its place outside a service, undo).
- **The spine**: Show mode's screen from #424 until the Tauri app: the plan down the middle with
  what is on, what the next press does and the way back.
- **The play**, **the stage** and **Backstage**: Plan mode's three columns: the plan's steps, the
  picked step as the room will see it, and the library with the look.
- **Queue**: what was lined up from a search in a show; it plays ahead of the plan's next step.
- **TAKE**: the button that puts on program what comes up: the app's `Up`, which the dashboard
  is told as `stage.upNext` and the phone as `next`. The preview monitor is its picture, when it
  has one: a live slot has none.
- **Next press**: what PgDn, Space or a clicker does next. **Going on by itself**: a step with
  `goes_on` moves on when its time is up or what it plays has ended.
- **Detour**: something shown off the plan. **Back to the plan** returns to where the plan was
  left, frame and point included.
- **Blackout**, or in the dashboard **Cover**: the stage hidden, without forgetting what is on. **Clear**: what is on taken off.
- **Scene**: one thing on stage, with an id of its own. A **frame** is one of its slides, pages,
  verses or stanzas.
- **Look**: the stage's background and how its text is set. **Layout**: what is seen and where:
  alone, beside a second thing, or over a band across its foot (a **lower third**).
