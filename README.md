# lantern

A native, offline-first presentation engine for live events: worship services,
conferences, classes, anything with a projector and someone running it.

> **Status:** early. The engine and a first desktop app (operator dashboard and
> stage window) work. Expect rough edges.

## Why

Whoever runs the screen at a live event works in two modes, often in the same hour:

- **Planned.** "First the welcome video, then hymn 12, then the announcements."
- **Live.** "The pastor just asked for Psalm 23, find it *now*."

The usual tools each cover one part. One app presents the hymnal, another plays
YouTube, a file manager finds the video, a PDF viewer shows the slides. lantern
puts all of that in one place:

- **One search box for everything.** Local folders are indexed in memory, so
  search is instant and works offline. It ignores accents and case, matches
  prefixes and forgives typos. Pasted links (YouTube, images, web pages) work
  right away. Online sources (YouTube search, the web, Bible APIs) plug in as
  extensions.
- **Plans with live slots.** Build an ordered list of steps ahead of time,
  under section headings that can carry a time budget, and leave *live slots*
  for the parts you can't plan. A step waits for you or goes on by itself.
  Showing something off-plan never loses your place.
- **Two modes: Plan and Show.** It opens in Show, ready to look something
  up and put it on: with no plan Enter shows it at once, and what you show
  can be kept as a plan afterwards. Plan builds the plan you then play.
  In Show the plan runs down the middle as a spine: what is on, what the
  next press does, and the way back after a detour are always in sight.
- **Two windows.** The operator's dashboard and the audience's stage are
  separate. The stage shows only what you *take* to it. A preview lets you
  check a search result before anyone sees it.
- **Words that read on any picture.** A lower third's words sit on a band,
  in your theme's colour unless the look picks one, and every word on the
  stage has a faint halo.
- **Native and fast.** No server, no browser required, no account.

## Repository layout

```
crates/
  resource/      shared vocabulary: Resource, Kind, Location, Query, the Source trait
  searcher/      in-memory index + federated search across sources
  orchestrator/  plans (steps, live slots) and the running session
  showman/       stage state: program/preview, frames, playback, blackout
  engine/        facade that wires everything together; what a UI embeds
  remote/        the phone remote: a small web server and page, over LAN or Tailscale
  web-protocol/  what the app and its YouTube window say to each other
  app/           the desktop app: operator dashboard + stage window (binary `lantern`)
  web/           YouTube's own player in a window of its own (binary `lantern-web`)
  ui/            the app's widgets and design tokens
sources/
  local/         local folders (music, videos, images, presentations, documents)
  link/          pasted links: YouTube, direct files, web pages
  clock/         time on the stage: a clock, a timer counting up, countdowns
  text/          what is typed after its bang, shown as text
  bible/         offline translations: verse text search + reference parsing
  youtube/       YouTube search: Data API key, or yt-dlp when chosen (!yt, on request)
  brave/         image search through the Brave Search API (!gi, on request)
```

The full design is in [ARCHITECTURE.md](ARCHITECTURE.md).

## Run the app

Linux builds are attached to each
[release](https://github.com/AlenEngineer/lantern/releases). To build from
source, install what the [operator guide](docs/GUIDE.md#run-the-app) lists,
then:

```sh
cargo build --release -p lantern-app -p lantern-web
cargo run --release -p lantern-app
```

Every requirement, the keys, plans, configuration and the phone remote are
in the [operator guide](docs/GUIDE.md).

## More

- [docs/GUIDE.md](docs/GUIDE.md): using the app, configuring it, the phone remote.
- [ARCHITECTURE.md](ARCHITECTURE.md#using-the-engine-on-its-own): the engine alone, and embedding it.
- [docs/ROADMAP.md](docs/ROADMAP.md): what's planned next.
- [CONTRIBUTING.md](CONTRIBUTING.md): how a change gets merged, and how releases are made.
- [AGENTS.md](AGENTS.md): where to find whether an idea is planned, decided or turned down,
  for contributors and their agents.

## What you show, and the services it comes from

lantern is a tool: what goes on the screen, and the right to show it, is up
to whoever runs it. In particular:

- **Showing something to an audience is a public performance.** Songs,
  lyrics, videos, pictures and Bible translations are usually copyrighted.
  Make sure you have the right to show them, for instance through a
  licence like CCLI for worship songs, or the owner's permission.
- **YouTube** videos play in YouTube's own player, as YouTube's terms
  allow; `!yt` searches with your own YouTube Data API key, under YouTube's
  API terms. Choosing [yt-dlp](https://github.com/yt-dlp/yt-dlp) instead
  isn't allowed by YouTube's [Terms of Service](https://www.youtube.com/t/terms),
  so it is off unless you choose it, and then it's your agreement with YouTube.
  Details are in the [guide](docs/GUIDE.md).
- **Image search** (`!gi`) uses your own key for the
  [Brave Search API](https://brave.com/search/api/) and is bound by
  Brave's terms for it. The images it finds belong to their owners.
- **The Windows download** carries GStreamer and poppler, under the GNU LGPL
  and GPL. `THIRD-PARTY-NOTICES.txt` in it says what each is, its licence,
  and where its source is.

This isn't legal advice; the rules differ by country.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution you
intentionally submit for inclusion in this work, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
