# Gallery and media

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The user-facing catalogue of apps: `GALLERY.md` at the repository
root, and the animated captures in `doc/`. This page maps each entry
to its app, the command shown, and the media file, so an agent editing
an app, the gallery or the README knows what depends on what.

Sources: `GALLERY.md`, `README.md`, `doc/`, `plugins/store-apps/*/ptyrc-app.toml`,
`plugins/store-apps/README.md`, `scripts/demo-apps.sh`, `scripts/demo-frames.sh`,
`scripts/lib-demo.sh`, `scripts/record-tapes.sh`,
`plan/sessions/22112026-01-migration/twins-removal.md`.

## How the gallery tells users to start an app

- In a running driver: `ptyrc app bricks`.
- With the driver: `ptyrc run --app 'flower -a' -- vim GALLERY.md`
  (`--app "NAME ARGS"` is repeatable; [[cli]]).
- `ptyrc app NAME` resolves to the Python twin while it exists; the
  shipped store app is `ptyrc app ptyrc/NAME` ([[store-apps]]). The
  gallery names the bare `NAME`.

## Entries

Order as in `GALLERY.md`. "Shows" combines the gallery caption and the
app's behaviour (manifest `summary`, options).

| section | app(s) | media | shows |
|---|---|---|---|
| (intro) | `flower -a` | `doc/flower.gif` | flowers planted next to a word of a vim buffer, following it as the text scrolls |
| confetti | `confetti` (`-a`) | `doc/confetti-all.gif` | pops of confetti behind the text where it does not change; fireworks, sparkle |
| flock | `flock` | `doc/flock.gif` | starlings over a sunset behind the text (Rust) |
| sand | `sand` | `doc/sand.gif` | a stream of sand piling on the text of an idle pane ([[draw-ext]] effect `sand`) |
| fishes | `fishes` | `doc/fishes.gif` | fishes swimming behind the text, hiding behind words |
| fishes (tank) | `tank` (twin: `fishes --tank`) | `doc/fishtank.gif` | fishes in one widget, bowl to tank |
| rain | `rain` | `doc/rain.gif` | drops falling behind text, splashing on lines ([[draw-ext]] effect `rain`) |
| cat | `cat` | `doc/cats.gif`, `doc/cats-2.gif` | cats on the text sleeping when nothing moves; second: with toys and food (`--toys`, `--food`, ...) |
| snake | `snake` | `doc/snake.gif` | a snake playing alone between the words |
| stars | `stars` | `doc/stars.gif` | a night sky, crossing moon, grass in a breeze (Rust) |
| snow | `snow` | `doc/snow.gif` | snow falling, lying on text with `--cover` ([[draw-ext]] effect `snow`) |
| window | `window` | `doc/window-1.gif`, `doc/window-2.gif` | a house window on a landscape; second: company appears when the pointer waves at the window |
| bricks | `bricks` | `doc/bricks.gif` | a brick-breaker playing alone over the text |
| pond | `pond` | `doc/pond.gif` | still water with rings breaking against words (Rust) |
| train | `train` | `doc/train.gif` | the land going by a train window, in a widget |
| gallery | `gallery` | `doc/gallery.gif` | framed pictures hung one after the other (border presets of [[draw-ext]] `borders`) |
| shore | `shore` | `doc/shore.gif` | a beach from above: waves, lace, tide (Rust) |
| globe | `globe` | `doc/globe.gif` | a snow globe in a quiet room, shaken now and then |
| life | `life` | `doc/life.gif` | Conway's life in braille behind the text (Rust) |
| fire | `fire` | `doc/fire.gif` | a fire in a widget, candle to hearth |
| Productivity: monitoring | `monitor` | `doc/monitor-2.gif` | load, logins, ports, disks in widgets ([[probe]] `probe.system`) |
| Productivity: post-it | `note` | `doc/post-it-note.gif` | a file pinned as a sticky note |
| Productivity: git | `git` | `doc/git-demo.gif` | head, status, log, pulse of a repository ([[probe]] `probe.git`) |
| Productivity: clock | `clock` | `doc/clock-2.gif` | a clock, digital to analog dial |
| Productivity: pomodoro | `timer` | `doc/timer.gif` | countdown / pomodoro / hourglass |
| Productivity: typing pace | `pace` | `doc/typing-pace.gif` | keys a minute and words typed most |

The productivity section carries the warning "These apps have not been
exercised by real users". Not in the gallery: `ask`, `marks`,
`minimap`, `flower` (only in the intro).

## Other media in `doc/`

| file | used by | shows |
|---|---|---|
| `doc/main.gif` | `README.md` (top) | the main demo: tools wrapped by the driver |
| `doc/monitor-2.gif` | `README.md` ("head-up displays") and `GALLERY.md` | the monitor widgets |
| `doc/confetti-all.gif` | `README.md` and `GALLERY.md` | confetti |
| `doc/tutorial.gif` | `README.md` | `ctrl+t ctrl+t` manager and starting clients ([[manage]]) |
| `doc/interact.gif` | `README.md` (link "pilot") | piloting a terminal with `ptyrc python` ([[python-pilot]]) |
| `doc/screenshot-monitor.jpg` | nothing in the tree | a still of the monitor |

All 32 files of `doc/`: `bricks.gif cats-2.gif cats.gif clock-2.gif
confetti-all.gif fire.gif fishes.gif fishtank.gif flock.gif flower.gif
gallery.gif git-demo.gif globe.gif interact.gif life.gif main.gif
monitor-2.gif pond.gif post-it-note.gif rain.gif sand.gif
screenshot-monitor.jpg shore.gif snake.gif snow.gif stars.gif timer.gif
train.gif tutorial.gif typing-pace.gif window-1.gif window-2.gif`.

## Provenance

- The media were committed between 2026-11-13 and 2026-11-17 (`git log
  -- doc`), before the store-app migration (2026-11-22): they show the
  Python twins ([[client-apps-python]]). The store apps were migrated
  to reproduce the twins' looks ([[store-apps#Twins|twins]]), so the
  media remain representative.
- No script in the tree produces the GIFs (the recording tool is not
  verified).
- `scripts/record-tapes.sh` records TUI tapes for tests
  (`rust/ptyrc-cli/tests/tapes/`: less, vim, htop, ranger, tmux), not
  gallery media ([[tapes-hands]], [[tui-support]]).

## Demo scripts

- `scripts/demo-apps.sh [snake|bricks|snow|--check]`: a vim buffer at
  110x34 with `flower --word flower`, `clock`, `cat`, `marks 'lazy dog'
  fox`, `rain`, `fishes --count 7`, `confetti --sparkle` (variants swap
  in `snake`, `bricks -a`, `snow --rate 40`). `--check` runs detached
  and asserts sprites, scrolling (flower and fishes follow the text),
  cleanup. `demo_app` (`scripts/lib-demo.sh`) starts
  `.venv/bin/ptyrc-app`: the Python twins, not the store apps.
- `scripts/demo-frames.sh [--check]`: dynamic frames over a private
  tmux server (120x36): vim with fishes, a noisy pane with a clock, an
  idle shell with sand; window 1 two vim splits; window 2 ranger beside
  a shell. Exercises [[tui-support]] presets and [[frames-dynamic]].
- [[scripts]] documents every script.

When a twin is removed, its lines in `scripts/record-tapes.sh`,
`demo-apps.sh`, `GALLERY.md` and the README commands are to be updated
(`plugins/store-apps/README.md`, "At the end of a wave";
`twins-removal.md`). Root files (`README.md`, `GALLERY.md`) are the
owner's: ask before editing.

## Divergences

- `GALLERY.md` "snow" section: the image alt text is `sand` for
  `doc/snow.gif`.
- `doc/screenshot-monitor.jpg` is referenced nowhere.

## See also

- [[store-apps]] — the apps behind each entry
- [[client-apps-python]] — the twins the media show
- [[scripts]] — demo and recording scripts
- [[overview]] — what ptyrc2 is
