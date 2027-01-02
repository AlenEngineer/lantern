# How Lantern looks

Lantern has two windows, both Svelte 5 pages in Tauri webviews: the
operator's dashboard (`ui/src/App.svelte`, `ui/src/dashboard/`) and the
audience's stage (`ui/src/StageApp.svelte`, `ui/src/stage/`). This page
says the rules they follow. The tokens live in `ui/src/lib/theme.css`.

## Colours are roles

Every dashboard colour is a CSS custom property named for a Matugen role.
`theme.css` holds a warm graphite dark baseline; when the desktop has a
Matugen palette, the backend sends it as `matugenColors` and the dashboard
sets the same properties over the baseline. A dashboard component never names
a colour of its own: it uses a role, a tally colour or one of the pinned
tokens below.

| Role | Used for |
| --- | --- |
| `--surface-dim` | the window's ground |
| `--surface`, `--surface-container-*` | panes and what sits on them, brighter as it comes forward |
| `--on-surface` | text and icons |
| `--on-surface-variant` | secondary text: facts, counts, hints |
| `--outline` | edges that must show: a field's, a plain button's, a track |
| `--outline-variant`, `--hair` | dividers |
| `--primary` | what is selected or saved, and Plan's solid buttons (*Solid buttons*) |
| `--primary-container` | a lower third's band on the stage, unless the look sets `band` |

Anything that has to be seen to be used (a button's edge, a field's edge,
a track) is at least 3:1 against its ground.

## Four tally states

The show's state is told by four pinned colours, the `--tally-*`
properties. A wallpaper theme never sets them, so a palette can never make
two of them alike or turn one into `--primary`.

| State | Colour | Where |
| --- | --- | --- |
| ON AIR | red, `--tally-live` | the program monitor's ring, the top bar's word |
| CUED / NEXT | green, `--tally-cued` | the preview monitor's ring, the step the next TAKE puts on |
| DETOUR / WARNING / OVER | amber, `--tally-warn` | off the plan, a missing file, a section over its time |
| COVERED | hatched black, `--hatch` | the program monitor and the top bar while the cover is on |

What is written on a solid tally colour uses its pair, `--on-tally-live`,
`--on-tally-cued` or `--on-tally-warn`; on the hatch, `--on-hatch` with
`--hatch-shadow`. They are pinned too, with `--stage-black` (a monitor's
empty screen), `--scrim` and `--on-scrim` (controls over a picture),
`--shadow` (what floats) and `--qr-ground` (a QR code needs a light ground to
scan).

Red means only that the audience sees it now. A warning never borrows
red or green. A state is never colour alone: each says its word
(`ON AIR`, `NEXT`, `DETOUR`, `COVERED`) or carries a mark.

Other states are tints of a role over the surface, never a new solid
block (*Solid buttons* lists the few there are): hover is `--on-surface` at
about 10%, selected is `--primary` at about 20%, disabled is half strength.

## Show mode: two calm columns

Show mode is for running the service. Nothing on it moves unless the
operator moved it.

- **Left: the plan.** The plan's sections and steps, the queue inline
  where it plays (what was lined up ahead of the plan), and the spares
  folded away under it until opened.
- **Right: the stage deck.** The preview monitor, dimmed, ringed green
  when something is cued; the program monitor, bright, ringed red while on
  air. Under program, one row of live frames (the slides, pages or verses
  of what is on), the frame on stage marked. Then one `Cover` control and
  one `TAKE`, with Overlays and undo beside them.
- In a window 1180px wide or narrower, that row wraps, and what is above it
  scrolls in a pane of its own: `Cover`, Overlays, undo, `Back to the plan`
  and `TAKE` are never cut off or scrolled away, and cover nothing, down to
  640×360. Titles are cut short first. A toast sits above the row, however
  many lines it takes.
- `TAKE` (`BEGIN` before the show's first) is solid green, and in a calm show
  the only solid button on the screen.
- `Cover` takes the stage to its backdrop and, by its scope, the sound
  too. The scene stays as it was beneath, so lifting the cover goes back
  to it.
- Search is a floating palette on `Ctrl+K`, gone when not in use. The window
  behind it isn't dimmed, so the monitors stay readable; a click outside
  closes it. It says what Enter does: play it now or queue it, by the search
  default.

## Plan mode: three columns

Plan mode is for building the plan. It has no stage red anywhere: nothing
in it is on air.

- **Left: the play**, the plan's sections and steps in order.
- **Middle, and widest: the stage**, the picked step as the audience will see
  it (but a long text, which the show splits, small on one slide), with what
  can be changed about it underneath: its words, its clock, whether it waits,
  its music. A picked section shows its own settings there.
- **Right: Backstage**, two tabs: the Library, to add from, and the Style of
  the slide, its section or the plan. In a window narrower than 1180px it is
  a drawer.
- Sections are flat headers over their steps, with their time budget. They do
  not nest. ↷ marks a step that goes on by itself, ♪ one with a sound of its
  own.

## Solid buttons

A solid block of colour is the loudest thing on the screen, so each one has a
single meaning, and only these exist:

| Button | Colour | When |
| --- | --- | --- |
| Start Show | `--primary` | Plan mode |
| TAKE / BEGIN | `--tally-cued` | Show mode |
| Pick up | `--tally-cued` | the banner after a crash |
| Back to the plan | `--tally-warn` | only during a detour |
| End the show | `--tally-live` | only once its first press armed it |
| Plan, in the Plan / Show switch | `--tally-live` | during a show, only once its first press armed it |
| Close Stage | `--tally-live` | only once its first press armed it |
| Group into section | `--primary` | Plan mode, while several steps are picked |
| Play, on a video's or sound's preview | `--primary` | Plan mode |

The top bar's status word is filled with its state's colour in the same way.

A notice that must be read, such as a show that couldn't be picked up, is a
pane under the top bar in both modes: a faint `--tally-warn` tint and edge,
the warning mark, and a ✕ that dismisses it. It is no solid block, and scrolls
rather than grow over the controls.

## The stage

The stage window is fullscreen, with no cursor and nothing that scrolls.

- **Backdrop.** The look's background colour, pure black by default, with
  the look's image over it, dimmed toward that colour by `dim` percent.
- **No black frames.** A new scene or page mounts unseen over the old one
  and fades in only once its picture has loaded; the old one stays fully
  visible beneath until the fade ends. A picture still loading after 5 seconds
  is waited for no longer: the look's colour fades in, until the picture is
  whole. The fade is the scene's own, or the show's `fadeMs` (0, 200, 500 or
  1000 ms).
- **A picture that can't be loaded** is never drawn as a broken one. The
  backdrop shows in its place, or a second item's title, and a monitor that
  shows it says why. No monitor shows the picture under a sound, so none says
  why that one failed. A reason wraps, down to a window 640px wide; one too
  long even so scrolls.
- **Text** is set as large as fits inside a safe margin, between the look's
  smallest and largest size times the show's text scale. Text that doesn't fit
  at the smallest size is more slides, split by an estimate for a 16:9 stage
  at a text scale of 100%. The smallest size is what slides are split for, not
  a limit: where a slide still doesn't fit (a narrower projector, a very wide
  font, a text that stays up in another step's look) it is set below that
  size, down to half of it. Past that, which only text made for it reaches,
  the rest is cut. Words stay whole, except on a slide with one too wide for
  it at that size: there, any word wider than the slide as set is broken at
  its edge. A text scale above 100% enlarges text with room to grow, and
  leaves a full slide about as it is. Text has a soft dark halo so it reads
  over any picture. A Bible passage shows its reference small in the lower
  right ("Juan 3:16 · RVG") unless the look turns it off.
- **Clocks, timers and countdowns** are large tabular figures.
- **A text slide's layouts:** centered; title and subtitle; lower third, its
  words on a band at the foot; or split, the words on one half and the
  picture on the other. In all but centered, the first line of each part
  between blank lines is its title. Where a part takes more than one slide,
  those that start inside its first line have that line, or what is left of
  it, as their title, and those that start on a later line are set as the
  words under a title are. So a heading is a title once, and a paragraph or
  verse that is the first line looks the same on all its slides.
- **Two things at once.** A step may carry a second item: beside, the scene on
  the left half and the second on the right; or lower third, the scene full
  and the second on a translucent band across the foot, tinted `band` or
  `--primary-container` and blurring what is under it.
- **Overlays** sit over whatever is on and under the cover: a logo in a
  corner, an alert bar or lower third, a clock in a corner.
- **Video and sound** play in the stage window: local files through the app's
  own loopback media server (ADR 14 in
  [ARCHITECTURE.md](../ARCHITECTURE.md)), with Tauri's asset protocol only
  when that server couldn't start, and YouTube through its embedded player.
  Both sit under the fades, the band and the cover.
- **Cover** fades the backdrop (black, or the look's image) over
  everything, and ramps the sound to silence when its scope takes audio.

## Shape and space

- Panes are `--surface` with rounded corners, set apart by space and
  brightness, not by lines. A shadow is only for what floats over the rest:
  the search palette, a menu, a dialog.
- Rows of the same kind share columns and a height with no lines between.
- Buttons are rounded rectangles (8–10px corners); chips and the status word
  are pills. A setting that is on or off is a switch; a
  choice of three or more is one segmented control.
- Spacing steps by 4px: 4 between buttons, 8–12 inside rows, 16 around a
  pane's content.
- Text is Inter. Numbers that change (clocks, lengths, counts) use
  tabular figures in the mono face (`.num`).
- A length is a clock, `m:ss` (`h:mm:ss` past an hour), with `~` before a
  guess: `0:06`, `~4:00`. Words such as "4 min behind" are for sentences
  about the schedule.
- What doesn't fit a row is cut at its edge, never wrapped. Show's controls in
  a narrow window are the exception (*Show mode*): they wrap, so that none
  is lost.
- The layout decides what fits and where a line breaks. A length that must be
  given, such as the least a button takes before its line breaks, is a
  `calc()` of named parts (its padding, its icon, its gap), never a sum
  written out as a number.

## Keys and confirmation

- A button may show its key in its label. The [guide](GUIDE.md#keys) lists the
  app's shortcuts. Typing goes to the search palette while it is open, so
  shortcuts are keys that don't type.
- `Escape` closes the topmost open surface.
- Acts that end or break the show (ending it, closing the stage window
  while on air) take two presses, and show that the first one landed.
- Ending a show whose changes are in no plan file says so, and names the log
  that has them. It never asks whether to keep them.
