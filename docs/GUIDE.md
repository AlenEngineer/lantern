# Lantern operator guide

How to install, run and configure the Lantern desktop app. The
[README](../README.md) is the short version, and says what you may show and
under which services' terms; the design, and the engine on its own, are in
[ARCHITECTURE.md](../ARCHITECTURE.md). Running Lantern to develop it, off your
own desktop, is in [CONTRIBUTING.md](../CONTRIBUTING.md#running-lantern-off-your-desktop).

## Run the app

Linux and Windows builds are attached to each
[release](https://github.com/AlenEngineer/lantern/releases). Lantern shows
its windows in the system's own webview, so it needs:

- **On Linux**, WebKitGTK 4.1 (`webkit2gtk-4.1`). Which videos and sounds
  play depends on the codecs WebKitGTK finds on the system.
- **On Windows**, the WebView2 that Windows 10 and 11 come with.
- **For PDFs**, `pdftoppm` (poppler). The Windows download carries it.
- **For PowerPoint files**, LibreOffice.
- **For the thumbnails** of videos and big pictures, `ffmpeg`. Without it
  they show an icon.
- `yt-dlp` only if you choose it for searching YouTube (see *Bangs*).

Building from source needs Rust 1.100 or newer and [Bun](https://bun.sh),
which builds the windows' pages into the app; on Linux also WebKitGTK's and
GTK 3's development files:

```sh
bun install --cwd ui --frozen-lockfile && bun run --cwd ui build
cargo build --release -p lantern-app
target/release/lantern
```

`lantern --version` and `lantern --help` answer and exit without opening
anything.

A PowerPoint file (`.pptx`, `.ppt`, `.ppsx`, `.pps`, or LibreOffice's
`.odp`) is shown as slides you step through, like a PDF. LibreOffice turns
it into one the first time it is shown, which takes some seconds, and
Lantern keeps the result until the file changes. Each slide is a picture
of how it ends: animations and transitions don't play. Fonts the computer
doesn't have are replaced, so a deck made elsewhere can shift a little; a
PDF exported from PowerPoint itself is always exact.

A sound file (`.mp3`, `.wav`, `.ogg`, `.flac`, `.m4a`…) is shown like
anything else: queued, taken, a step in a plan, played, paused and jumped in
from its timeline. It has no picture, so a picture, slides, a passage or
pages that were on stage stay there while it plays. Whatever goes on stage
next takes the sound's place.

### The two windows

The **dashboard** is the operator's; the fullscreen **stage** is the
audience's. Lantern starts with the dashboard alone. Open the stage with F7,
or **Open Stage** in the status menu (the word at the top right: IDLE,
ON AIR…), and put it on the projector (see *Putting the stage on the
projector*). It stays open, showing its background, when a show ends or you
go back to Plan, until you close it the same way or quit. The mouse pointer
is never drawn on it. Closing the stage never closes Lantern; closing the
dashboard quits.

What drops the projector takes two presses while it is in use, and the first
one says so.

Across the top of the dashboard: the **Plan | Show** switch and the plan's
name, the time of day and whether the running section is on track, Search,
and the status menu. That menu holds what you may change mid-show: what the
Cover hides, its backdrop, the fade between things (cut, 0.2, 0.5 or 1
second), the text size, muting the stage, the stage window, the phone
remote, Settings and **End the show**. The fade, the text size, the Cover's
choices, the mute, and the logo and corner-clock overlays last until Lantern
closes; an alert banner clears when the show ends.

### Keys

| Key | Does |
| --- | --- |
| Ctrl+1, Ctrl+2 | Plan mode, Show mode |
| PgDn, → | in Show, next: the next slide or page, then the plan's next step (what clickers send) |
| PgUp, ← | in Show, back: the slide or page before, then the step before |
| Space | in Show, next, as PgDn |
| Ctrl+B | Cover on and off; while covered, next and back only lift it, onto the same picture |
| Ctrl+K, `/` | open the search; in Show, typing a letter or `!` opens it too |
| Ctrl+O | your saved plans |
| Ctrl+Z | in Plan, take back the last edit; in Show, put back what the button beside Overlays names |
| F7 | open or close the stage window |
| Ctrl+, | settings |
| Esc | close what is open on top; with nothing open, during a detour, back to the plan |

In Show, a key held down counts once. PgDn and PgUp work while you search or type a
name too; only an open dialog (Settings, your saved plans) stops them.

In the search:

| Key | Does |
| --- | --- |
| ↑ ↓ | pick a result |
| Enter | queue it, or play it now: the switch beside the box says which |
| Shift+Enter | the other of the two |
| Tab | complete a typed bang |
| Backspace | at the start of the box, take the bang chip away |

In the plan's steps, while planning: ↑ ↓ pick a step, Alt+↑ ↓ move it, Del
removes it, Shift or Ctrl and a click pick several.

The keys are fixed: they can't be changed in Settings or in the config.

### Plan and Show

Lantern is always in one of two modes. It opens in **Plan**, on the plan you
changed last; only after a crash or a quit in the middle of a show does it
open in Show, ready to pick that show up.

- **Plan** is for making plans. Nothing there reaches the projector.
- **Show** is in front of people. A show always runs, of the open plan or of
  none.

**Start Show**, over the plan's steps, goes to Show and puts the first step
on. Ctrl+2 goes to Show and waits: the first step is in the preview, and
nothing is on the projector until you press **BEGIN**.

**End the show**, in the status menu and pressed twice, empties the
projector, drops the queue and goes to Plan. Going to Plan by the switch or
Ctrl+1 ends the show too. The stage window stays open and empty.

What happens in a show never changes the plan's file. If the show has
something no plan has (what was shown with no plan, for one), Lantern says
so as it ends and names the show's log, where all of it is kept. It doesn't
ask whether to keep it.

A plan's file changed or removed outside Lantern while the plan is open is
left as it is: the next edit is saved in a copy beside it (`sunday-2.json`),
which is then the plan open, and Lantern says so.

While a show of a plan runs, that plan can't be edited and no other plan can
be opened: end the show first.

### Planning

Plan mode has three columns.

**The play**, on the left, is the plan's sections and steps in order, or your
saved plans when none is open. Click a step to work on it, drag it (or
Alt+↑ ↓) to move it, Del to remove it. **+ Slide** adds a text slide after
the picked step. Pick several with Shift or Ctrl and **Group into section**
puts a heading before the first. A section holds the steps after it, up to
the next heading; sections don't nest. ↷ marks a step that goes on by
itself, ♪ a step with a sound of its own, and a line down the side the
steps that sound goes on under.

**The stage**, in the middle, is the picked step as the audience will see it,
drawn as you type, and under it what can be changed. A long text differs: here
it is small on one slide, and the show splits it into more. So does a PDF or a
slide deck, which here is only its name.

- **Text**: its words; a blank line starts a new slide. **Insert verse**
  finds a Bible passage and adds it as a step of its own right after.
- **A clock**: a countdown, a countdown until a time of day, the time, or a
  timer counting up, with a heading ("We start in").
- **Advance**: **Wait** for you, or **Auto**: a video or a sound goes on when
  it ends, anything else after its length.
- **Music**: a sound from the library that plays under the step. It can keep
  playing through the rest of its section, and go down under a step that has
  a sound of its own.

With a section picked, the middle has the section instead: its title; its
**time budget** (`15` is fifteen minutes, `4:30` four and a half);
**Straight on**, so every step goes on by itself; **Loop**, for ever or a
number of rounds; and **Mix**, a new order each round.

**Backstage**, on the right (a drawer in a narrow window), has two tabs.
**Library** searches as the search does, or lists a media folder's files;
**+ Plan** or a double click on a result adds it after the picked step, and
anything can be dragged into the play. An image dropped on the middle column
becomes the step's backdrop, a sound its music. **Style** is the look of the
picked slide, its section or the whole plan: a text slide's layout
(centered, title and subtitle, lower third, split), the backdrop and how far
it is dimmed, the font, the size and the colour. What isn't set comes from
the level above, and **Reset** gives it back.

A step whose file is missing says so in amber.

### Running a show

On the left is the plan: click a step to line it up. What you queued sits
where it will play, ahead of the plan's next step. On the right, the
**preview** (ringed green) is what comes next, and the **program** (red
while on air) is what the audience sees. Under them, the slides or pages of
what is on, to click; then Cover, Overlays, undo and **TAKE**.

- **TAKE** puts on what the preview shows: a step you clicked, else the front
  of the queue, else the plan's next step. A step that goes on by itself turns
  its slides first; then the front of the queue goes on, else the plan's next
  step. A step you clicked waits for its TAKE. A live slot or a blank step has
  no picture to preview: the button names it, and TAKE goes to it all the same.
- **Next** (PgDn, →, Space or a clicker) turns what is on to its next slide
  first, and takes once there is none left.
- A video or a sound starts as it goes on. Pause it or jump in it on the
  program monitor.
- **Something off the plan.** Search and press Enter: the result is queued,
  or played now with **Play now** or Shift+Enter. The plan keeps its place.
  What is played now is a detour: the top says **DETOUR**, and **Back to the
  plan** (Esc) returns to exactly where the plan was left: the same step, the
  same slide or page, and a video or song paused at the point it had reached.
- **Cover** (Ctrl+B) hides the picture, the sound or both, as the status menu
  says, over black or the look's backdrop. What was on is kept beneath.
  Nothing moves on behind it, and taking something lifts it.
- **Undo** puts back what was on before the last take, or a queued thing you
  just removed; the button names it. After **Back to the plan** it brings back
  the detour you left. Taking the same picture or page again changes nothing on
  stage, so Undo skips it.
- **Overlays** sit over whatever is on, under the Cover: a logo in a corner, an
  alert bar or lower third you type on the spot, and a clock in a corner.
- **Spares** are things an older plan kept on its standby shelf: click one to
  queue it, ▶ to play it now.

Sections report and never stop you: a finished one folds to one line with how
long it took and, in amber, how far over its budget it ran. One with a step you
jumped over stays open, that step undimmed, so you can still go back to it.

**With no plan open**, Show lists your saved plans until something is shown.
From then on, what you show builds up on the left as a plan of its own.
**Keep as a plan**, under it, asks for a name and saves it with your plans, and
the show goes on. The button then says **Keep in** and that name: press it
again to save what was shown since.

Lantern keeps each show as it goes, in `~/.local/share/lantern/shows`. If it is
closed or crashes in the middle of one, it comes back in that show with nothing
on the projector until **Pick up**, which puts back what was on: the same slide
or page, a video or song paused where it was (within a few seconds). A long
text can come back on another of its slides if `[stage]` in `config.toml` was
changed in between, or if a plan with no steps and a look of its own had left
it on; Next or Back turns to the right one. The show's clock goes on from when
it started. **End show** instead ends it for good. A show nothing was done in
is not brought back: with no other to bring back, Lantern opens in Plan, on the
plan it was started with.

If a show cut short can't be picked up, or a show's file that may be the last
one can't be read, a notice under the top bar says which and why, until you
dismiss it.

### Bangs

Start the search with a bang to ask only one kind of source. The bangs are a
row of chips under the box: click one or type it. Once typed, the bang turns
into a chip in the box, which keeps only what you're looking for.

| Bang | Searches |
| --- | --- |
| `!b` | the Bibles: verse text, or a reference like `!b jn 3 16` |
| `!f` | the media folders |
| `!h`, … | one folder, by the bang you gave it in Settings |
| `!yt` | YouTube, with a YouTube Data API key or yt-dlp (Settings → Online) |
| `!gi` | images on the web, through the [Brave Search API](https://brave.com/search/api/) (needs a key) |
| `!t` | a clock, a timer or a countdown (see *Time on stage*) |
| `!x` | nothing: it shows what you type (see *Your own text*) |

`!yt` and `!gi` go over the network and take a few seconds, so they search
when you press Enter instead of as you type, and a plain search never asks
them. With neither a key nor yt-dlp, `!yt` says how to set one up; a pasted
YouTube link needs neither. Image search uses SafeSearch strict.

A file that is in none of your media folders, like something you just
downloaded, doesn't have to be moved into one. Paste or type its path in
the search (`~/Downloads/video.mp4`), or copy the file in your file
manager and paste that, and it is a result like any other. A plan that
shows such a file depends on it staying where it is.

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

Point the folder at it in `config.toml` with `names = "~/himnos.tsv"`, and each file is shown and found by its title. A
file's extension can be left out, a file in a sub-folder is named by its
path from the folder (`coros/005.mp4`), lines starting with `#` are
skipped, and a file the list leaves out keeps its own name. The list is
read when the folder is indexed: after editing it, save Settings or start
Lantern again.

A number finds the file numbered so whatever zeros it is written with:
`4` finds `004` first, then `040`, `041`, `400`.

Every source declares its own bangs (`Source::bangs`), so a new source
brings its own.

**YouTube** videos play in YouTube's own player, in the stage window, as
YouTube's terms allow; it shows YouTube's own controls for a moment after a
jump or while paused, and any ads YouTube plays. They always come from the
network: Lantern doesn't download them, so a service that must not depend on
the connection needs the video as a file.

`!yt` searches with your own YouTube Data API key, under YouTube's API terms
(free, about 100 searches a day; you make it in Google's console and paste it
in Settings → Online). Lantern ships no key of its own and never signs you
in. In the same place you can choose
[yt-dlp](https://github.com/yt-dlp/yt-dlp) for the searches: both
`official-first` and `yt-dlp-first` search with it when there is no key, or
when the key's search fails. YouTube's
[Terms of Service](https://www.youtube.com/t/terms) don't allow that, so it is off unless you choose it, and then it's your choice and your
agreement with YouTube.

### Plans

Every edit is saved as you make it, to
`~/.local/share/lantern/plans/<name>.json` (or under `$XDG_DATA_HOME`);
there is no Save to press. If the file can't be written (a full disk, a
folder you can't write to), a notice in the dashboard says so and why. The
edit is then only in the plan as it is open: opening another plan loses it. The
next edit tries the file again, with all of them.

**New plan** asks for a name, and never replaces another plan of the same
name (`sunday-service-2.json`). Given the name of a template an older Lantern
saved, it starts from that template. Ctrl+O lists the saved plans, the one
changed last first. A plan is one file: copy it to another computer to open
it there, where the media it shows has to be at the same paths. To delete
one, delete its file.

Ctrl+Z takes back the last edit, up to 50 of them; opening another plan
starts afresh. There is no redo.

A plan made with an older Lantern opens here, with its loops, drawn orders and
joined steps as its sections' settings where a section can say them. Once
saved, the older Lantern can't open it. What this one can't make, such as
live slots, notes, black screens, spares, the time the service starts, or
folders and Bibles of the plan's own, it keeps and plays by.

**Your own text.** `!x Bienvenidos` shows what you typed. ` | ` starts a
new line and ` || ` a new slide, since the search box has one line:
`!x Feliz sábado | a todos || Dios les bendiga` is two slides. Like
anything else it can be shown, queued or added to the plan.

**The verse in the corner.** While a Bible passage is on stage, its lower
right corner says where it is and in which Bible ("Juan 3:17 · RVG"),
following the verse as you step through. It sits in the margin the text
leaves free. `no_reference = true` under `[stage]` hides it.

**Time on stage.** `!t` finds what shows time: **Clock** (the time of
day), **Timer** (counts up from when it's shown) and countdowns. `!t 7` is a
seven-minute countdown, `!t 2:30` one of two and a half minutes, and also
one to half past two. A plain search for "clock", "timer" or "countdown 7"
finds them too. They're shown, queued or added to the plan like
anything else; a countdown counts from the moment it goes on stage, stops at
0:00, and in a plan has its length, so a step set to go on by itself moves
on when it runs out. Their figures are set several times larger than a
passage's text, in the stage's font and colours.

**Stage look.** The look of every plan is the `[stage]` table of
`config.toml`; a plan, a section or a slide can set its own over it (Plan
mode, Backstage → Style). It has a background colour and image (covering the
screen, also shown when the stage is empty), the text colour, the font, and
a size range. Text is set as large as fits between the two sizes, so a short
line is big and a long passage shrinks to fill the screen. Text that doesn't
fit even at the smallest size is split into more slides, at its lines, then
sentences, then words, about even in length; PgDn and the arrows step
through them like verses. A short heading, or a short closing line such as
"Amén.", stays with the text next to it, even where a paragraph has to be
split to make room for it. A short heading further down moves to the next
slide with its paragraph when the text ends with a long paragraph. When it
ends with a short line, such as a quote's source or a closing line, the short
lines further up aren't moved, since they may be sources too. A heading can
then end a slide, and a source can start the one after its quote: leave a
blank line between quotes to keep each with its own source. In the styles with
a title, the slides that start in the text's first line are set as a title,
and those that start on a later line as the words under one; so a long
paragraph or verse that comes first looks the same on all its slides. The
split is worked out before the text is drawn, so it can come a little early,
more so in a font other than Inter. A slide of a long text is never cut. Where
one still doesn't fit, it is set under the smallest size: on a projector
narrower than 16:9, in a very wide font, or where it stays up while a step
with another font comes on. A word too long for the slide even at the smallest
size, such as a web address, is broken at the slide's edge. In Show, the
dashboard's monitors are true miniatures of the stage.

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

The status menu's text size, set above 100%, enlarges text that has room to
grow. A slide that is already full stays about as it is.

**Time.** While a show runs, the top of the dashboard says how the running
section keeps to its budget: "on track", or how far behind. It warns, it
never stops you. A step's length is the one set for it, else the one its
source gives, else its real length once loaded, else a guess shown as
`~4:00`.

### Configuration

**Settings** (Ctrl+,, or the status menu) edits the config from the app: the
media folders, the Bibles, YouTube and the web search keys, the phone
remote's port, the service hooks, the colours file, and what Enter does in
the search. **Save** writes the file and applies it at once: the folders and
Bibles are reindexed and the colours reload, no restart. It rewrites the
file, so comments in it are not kept. The rest is set in the file itself.
A file Lantern couldn't read, or one changed outside it since it started, is
never written over: Save says so, and a restart reads the file again.

The media folders are watched: a file added, removed or renamed shows up in
search about a second later, without a reindex. A folder that isn't there
when Lantern starts, such as an unplugged drive, isn't watched until the next
save or start.

The app reads `~/.config/lantern/config.toml`, or the file named by
`LANTERN_CONFIG`. Relative paths are relative to the config file, and `~`
works. Unknown keys are errors, so a typo is caught instead of ignored. An
older file's `[keys]`, `no_motion`, `always_download`, `see_through` and
`no_blur` still load, and do nothing.

```toml
# Settings go before the first [[folders]] or [[bibles]], or TOML reads
# them as part of that table.
brave_api_key = "…"       # optional, for !gi image search
colors = "~/.config/amane/colors.json"  # optional, see below
stage_output = "HDMI-A-1"  # optional: the stage's screen on Hyprland, see below
youtube = "official"      # or "official-first", "yt-dlp-first", see Bangs
youtube_api_key = "…"     # optional, for !yt
on_service_start = "dunstctl set-paused true"   # optional, see While it shows: as showing starts
on_service_end = "dunstctl set-paused false"      # and as it ends

[[folders]]
path = "~/Videos"
label = "Videos"          # optional
bang = "v"                # optional: !v searches only this folder
names = "~/videos.tsv"    # optional: titles for its files, see Bangs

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

Folders and Bibles are indexed in the background at startup.

The dashboard's colours are Material colour roles (`primary`, `surface`,
`on_surface_variant`…). `colors` names a JSON file of them in the format
[Matugen](https://github.com/InioX/matugen) templates write, so a desktop
themed from its wallpaper can theme Lantern too; the file is read again
whenever it changes. Without it, Lantern uses a warm dark palette of its own. [docs/DESIGN.md](DESIGN.md) says which role goes where.

### Putting the stage on the projector

The stage opens when you ask for it (F7, or **Open Stage** in the status
menu), fullscreen.

- **On Hyprland**, `stage_output` in `config.toml` names the screen it goes
  to, as `hyprctl monitors` does (`HDMI-A-1`). Without it, or with that
  screen unplugged, it opens where Hyprland puts it. With the stage on another
  screen than the dashboard, the keyboard stays with the dashboard.
- **Elsewhere**, move the window to the projector yourself, by your desktop's
  own keys. Its title is "Lantern stage"; the dashboard's is "Lantern".

Closing it while something is on air is asked twice: the first press only
arms the button, so one stray press can't drop the projector to the desktop.

### While it shows

While a show of a plan runs, or the stage window is open, Lantern asks the
desktop not to turn the screens off: a still slide through a sermon, or the
empty stage after it, is not idleness, and a screen locker would draw over
the stage. It asks `org.freedesktop.ScreenSaver` on the session bus, which
hypridle, KDE and GNOME answer. `no_keep_awake = true` switches this off.

For as long, it also asks the notification service to hold its popups, with
the `Inhibit` that KDE added to `org.freedesktop.Notifications`: a popup over
a fullscreen window is in front of everyone. Most other notification daemons
have no such call. For those, name a command to run as showing starts and one
as it ends, under Settings → **Service hooks** or in the config:

```toml
on_service_start = "dunstctl set-paused true"
on_service_end = "dunstctl set-paused false"
```

They run in `sh` (`cmd` on Windows), and Lantern doesn't wait for them. If
Lantern is killed mid-service, the end command never runs.

Lantern can't keep a popup off one screen by itself: on Wayland a
notification daemon draws on a layer of its own, and most put it above
fullscreen windows. To keep popups off the projector for good, show them
only on the dashboard's screen: in mako, `output=eDP-1` (your laptop's
screen, as `hyprctl monitors` names it); in dunst, `follow = none` with
`monitor =` that screen's number.

## Phone remote

Lantern serves a small web page that runs the show from a phone: next and
previous, go to a step of the plan, play or pause, black out or clear the
stage, go back to the plan, and search, then show a result, line it up or add it to the plan.
Turn it on with **Phone remote** in the status menu, which shows its address
and a QR code. The phone needs no app, only a browser. It has no volume and
no picture of the stage.

**Pair each phone.** Scan the QR code and give the phone a name. It is then
listed under the code, and connects by itself from then on at that address,
also after Lantern restarts. Each code pairs one phone, and a new one takes its
place; **New code** replaces one you don't want used. **Remove**, pressed twice,
disconnects a phone at once and replaces the code, so it needs the new one to
come back.

**Choose what each phone may do**, under its name in the status menu. The phone
changes at once, with nothing to pair again.

- **Owner** has the whole remote. Every phone starts as one.
- **Clicker** has only **Previous** and **Next**, for a speaker. Leave it at
  **Any section**, or pick one of the open plan's: the phone then works only
  while that section is on, and stops at its first and last slide. It also
  waits while something off the plan is on, or while what you queued or picked
  outside the section comes next. Its Next still lifts the Cover, as yours
  does. Renaming the section changes nothing. With another plan open the phone
  waits, and the menu says **Another plan's section**. To pick a section, the
  plan must be saved.

**A pairing belongs to one address of the computer.** If that address changes,
as when the router gives it another, or you go from Wi-Fi to Tailscale, the
phone asks for a name again. **Remove** its old entry on the computer first,
or its name is refused as taken, then pair it with the code shown now.

- **Same network (LAN).** The server listens on every IPv4 address of the
  computer, on a fixed port, so the address on a phone's home screen works for
  as long as the computer keeps its own: save it there once the phone is
  paired. Scan the QR code, or type
  the address shown beside it. The
  phone and the computer must be on the same Wi-Fi or wired network.
- **Over Tailscale.** Install [Tailscale](https://tailscale.com/) on the
  computer and the phone, sign both into the same tailnet, and open the
  computer's Tailscale address (its `100.x.y.z` IPv4 or its IPv6 address)
  with the same port and `/?pair=` code. The server also listens on every IPv6
  address, so a phone given an IPv6 address by Tailscale connects too. No
  router setting or port forward is needed.
- **Who gets in.** The page itself is open to anyone who can reach the port,
  but what it shows and what it can do need a paired phone. A phone just paired
  has the whole remote until you make it a **Clicker**, so show the QR code only
  to people you trust. A paired phone's own address lets in whoever has it:
  don't share that one.

The phone does what a key does in Show. While the computer is in Plan, the
phone only says that it is planning. The design is in the `lantern-remote`
crate docs (`crates/remote/src/lib.rs`).
