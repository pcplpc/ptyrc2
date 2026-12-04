# TUI support presets

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Per-program knowledge for the frame model. A preset recognises one
program from the screen alone and tells the core what the generic
heuristics cannot guess: which rows are static chrome, where a pane's
view sits in its document, what identifies the content, how the screen
splits into panes, and which panes repaint in place. The core is
app-agnostic: anything that names a program lives in
`plugins/tui-support/`, never in `ptyrc-core` or `ptyrc-server`.

Sources: `rust/ptyrc-core/src/plugin.rs`, `rust/ptyrc-cli/src/plugins.rs`,
`rust/ptyrc-core/src/frames/mod.rs` (consumer),
`plugins/tui-support/{tmux,vim,ranger,htop,glances,agent-tui}/src/lib.rs`,
`plugins/tui-support/tmux/src/server.rs`,
`plugins/tui-support/tmux/tests/compose.rs`,
`plugins/tui-support/ranger/tests/{screens.rs,screens/*.ans}`,
`plan/design.md` ("Plugins").

## The contract

The trait is `ptyrc_core::plugin::TuiSupport` (full description in
[[plugin-api]]). Every method receives a `PaneView`:

| field | meaning |
|---|---|
| `grid: &Grid` | the whole screen grid ([[vt-grid]]) |
| `rect: Rect` | the pane being asked about |
| `area: Rect` | the rectangle a preset segmented to produce this pane; equal to `rect` otherwise |
| `cursor: Option<(u16,u16)>` | screen cursor, if inside `rect` |
| `title: &str` | terminal title (OSC 0/2) |
| `alt_screen: bool` | alternate screen active |

`PaneView::row_text(row)` returns the text of pane-relative row `row`,
wide-glyph spacers (`width == 0`) skipped.

| method | returns | default | used for |
|---|---|---|---|
| `name()` | `&'static str` | — | identification |
| `detect(pane)` | `f32` in 0..1 | — | confidence; the preset is consulted when `>= 0.5` |
| `chrome(pane)` | `Option<Chrome>` `{top,bottom,left,right}` | `None` | rows/columns that do not scroll |
| `view_hint(pane)` | `Option<ViewHint>` `{row,col: Option<i64>}` | `None` | absolute position of the view's top-left in the document |
| `frame_key(pane)` | `Option<String>` | `None` | identity of the content (file, window) so a frame is found again |
| `segment(area)` | `Option<Vec<Rect>>` | `None` | panes of an area, replacing the generic segmentation |
| `tuning(pane)` | `Tuning {settle_ms, commit_ms, monitor}` | `Tuning::default()` | overrides of frame heuristics; `monitor: true` = the pane repaints itself: every change is an edit of the rows in view, no scroll/jump/island, no chrome learned |

## Registration and precedence

`rust/ptyrc-cli/src/plugins.rs`:

- `tui_support()` returns, in order of precedence:
  `Tmux`, `Vim`, `Ranger`, `Htop`, `Glances`, `AgentTui`.
- `engine(transparent, presets)`: `transparent` gives `PassThrough` (no
  screen model, no preset); otherwise `ScreenEngine::new(supports,
  draw_ext())`, with `supports` empty when `presets` is false.
- `ptyrc run --no-presets` disables presets (help text: "No per-app
  preset (vim, tmux...): generic heuristics"). `ptyrc replay` takes
  `--presets` / `--no-presets`, else the tape header's `presets` flag
  ([[tapes-hands]]). `ptyrc tmux` always runs with presets ([[tmux]]).
- Each preset is a crate `ptyrc-tui-<name>` (agent-tui: `ptyrc-tui-agent`)
  depending on `ptyrc-core`, `ptyrc-vt` and, for regex users, `regex`.
  `ptyrc-cli/Cargo.toml` lists them by path. `ptyrc-box` links no preset.

## How the core consults presets

In `Frames` (`rust/ptyrc-core/src/frames/mod.rs`; see [[frames]],
[[frames-dynamic]]):

- Whole screen: `detect` of every preset is recomputed on a resize, an
  alt-screen switch, or when `detect_due` (per design: two rows
  changed, or the title changed, else once every `DETECT_EVERY` = 1 s). The results are cached in
  `screen_conf`. The screen key is the first `frame_key` of a preset
  with confidence `>= 0.5`, in precedence order.
- Choosing a preset for a pane (`Frames::detect`): the highest
  confidence `>= 0.5`; ties go to the earlier preset.
- Segmentation of the whole screen: only the preset surest of the
  screen is asked to `segment` (an app at the top left of a tmux looks
  like the screen to its own preset). If it returns rectangles, they
  become the leaves.
- Nested segmentation: every rectangle the generic segmentation
  reaches (a tmux pane, a box interior) is asked of the presets that
  detect it; results cached per rectangle (at most 64 entries, entries
  older than `NESTED_KEEP` = 10 s dropped). A full-height rule inside a
  rectangle cuts it before a preset is asked.
- Two presets deep: each pane returned by preset A is offered once to
  the other presets (`Frames::nest`, excluding A); the second level is
  final. `PaneView::area` is then A's pane.
- Per pane, the chosen preset is asked `chrome`, `view_hint`,
  `frame_key`, `tuning` together (`Frames::advise`).
- Keys compose (`Frames::full_key`): `screen_key/pane_key` when both
  exist and differ, e.g. `tmux:work:1/vim:main.rs`. Design example:
  `tmux:in:0/htop:processes`.

## Presets

### tmux (`plugins/tui-support/tmux`)

- Recognised by its status line on the last row, else the first row of
  the whole grid:
  - `STATUS = ^\[([^\]]+)\]\s+((?:\d+:\S+\s*)+)` — session in brackets,
    then window entries `N:name`.
  - `CURRENT = (\d+):\S*?\*[A-Z]*(?:\s|$)` — the window flagged `*`.
- `detect`: 0.9 only when `rect` is the whole grid and the status
  parses; 0.0 otherwise (what a tmux pane shows is another preset's).
- `frame_key`: `tmux:<session>:<window index>`, so the panes of a
  window are found again after a window switch.
- No `chrome`, `view_hint`, `segment` (the generic segmentation finds
  tmux's pane borders).
- `tmux::server` (used by `ptyrc tmux`, see [[tmux]]): `Server`
  (`enclosing()` from `$TMUX`, `at(socket)` = `-S`, `named(name)` =
  `-L`, `default_server()`), `Server::run(words)`, `session(target)`
  via `display-message -p '#{session_id}\t#{session_name}'`,
  `clients(session)` via `list-clients -F` (control clients dropped,
  most recently active first), `option`/`set_option`/`unset_option`,
  `swap(tty, argv)` = `detach-client -t TTY -E 'exec ARGV'`. Constants
  `OPTION = "@ptyrc"`, `OPTION_ERROR = "@ptyrc-error"`. `quote(word)`
  shell-quotes; `session_name(name)` = `tmux-<name>` (first 48 chars,
  non `[A-Za-z0-9._-]` replaced by `_`).

### vim (`plugins/tui-support/vim`)

Vim, Neovim, vi; screen and title only.

- Regexes: `RULER = (\d+),(\d+)(?:-\d+)?\s+(All|Top|Bot|\d+%)\s*$`;
  `MODE = ^-- (INSERT|VISUAL|VISUAL LINE|VISUAL BLOCK|REPLACE|SELECT|TERMINAL)( --|\b)`;
  `GUTTER = ^\s*(\d+) ` (line-number column).
- `detect` (0 if `rect.h < 3`), additive, capped at 1.0:
  - ruler found: +0.6 — in the last 3 rows of the pane, or on the
    status line right below the pane (a window of a split);
  - mode line on the last row: +0.4;
  - at least 2 rows that are exactly `~`: +0.4;
  - title ends with `VIM`, `NVIM` or `- Nvim`: +0.3.
- `chrome`: `bottom` = rows from the ruler row to the pane bottom; else
  1 if the pane reaches the screen bottom (command line); else 0.
  `top` = 1 when a tab line is detected: pane at `y == 0`, `h >= 3`,
  row 0 at least 80 % highlighted (inverse, underline or non-default
  background) and row 1 under 20 %. `bottom` is capped so one body row
  remains.
- `view_hint.row`: if every body row up to the first `~` row carries a
  consecutive line number (at least 2 body rows), `first number - 1`;
  else 0 when the ruler says `Top` or `All`; else none. Relative or
  wrapped numbers break the run.
- `frame_key`: split window: `vim:<name>` from the status line below
  the pane (text before the ruler, `[+]` and `[RO]` stripped); whole
  screen: `vim:<name>` from the title minus ` - VIM`, ` - NVIM` or
  ` - Nvim`; else none.

### ranger (`plugins/tui-support/ranger`)

Miller columns without borders; columns are inferred from selected
entries.

- `Look::of(grid, area)` requires `h >= 4`, `w >= 12`; title row
  matches `TITLE = ^\S+@\S+ ([/~]\S*)` (path captured); last row is a
  status row (`PERMS = ^[-dlcbps][-rwxsStT]{9} ` or
  `POSITION = (\d+)/(\d+)\s+(All|Top|Bot|\d+%)\s*$`) or a console line
  starting with `:`, `/`, `?`, `!`.
- Columns: runs of inverse cells of length `>= MIN_RUN` (3) on the body
  rows, sorted and deduplicated; gaps between runs (one blank cell
  separates columns) become columns too, so an empty parent or a file
  preview gets the space left. `selected` = POSITION's first number - 1.
- Main column (`Look::main`): 0 with one column, 1 with two, else
  `n - 2` (the preview is on its right). Directory = title path up to
  the last `/`.
- `detect`: 0.9 with a status row, 0.6 with a console, whole area or
  one of its columns (matched against `PaneView::area`).
- `segment`: title row, status row, then each column; refused under 2
  columns.
- `chrome`: whole area only: `top 1, bottom 1`.
- `view_hint`: main column only: `selected - (row of the inverse entry)`.
- `frame_key`: `ranger:<dir>` for the main column, or the whole area
  when it is not the whole screen.
- `tuning`: columns right of the main one (the preview) are monitors.
- Tests: `tests/screens.rs` feeds `tests/screens/*.ans` (ranger 1.9.4,
  80x16, captured with `ptyrc text --ansi`): `home`, `file`, `scrolled`,
  `root`, `console`, `empty`, plus nested in tmux and a negative.

### htop (`plugins/tui-support/htop`)

Main screen only.

- `Look::of` requires `h >= 5`, `w >= 20`; the last row starts with
  `F1Help` followed (after spaces) by `F2Setup`; the header is the first
  row (above the last two) whose every cell has a non-default backdrop.
- Parts: meters = rows above the header; table = rows between header
  and function bar.
- `detect`: 0.9 for the whole area, the meters or the table.
- `segment`: meters, header row, table, function bar (empty rects
  dropped).
- `chrome`: whole area: `top` = through the header, `bottom 1`; a part:
  `Chrome::default()` (nothing learned in the table).
- `frame_key`: `htop:meters`, `htop:processes` (also for a non-screen
  whole area); none for the whole screen.
- `tuning`: every part is a monitor.

### glances (`plugins/tui-support/glances`)

- `Look::of` requires `h >= 6`, `w >= 40`; scans rows top-down
  collecting full-width rules (every cell `─`) until a row holding
  `TASKS <digits> (` … ` thr)`; at least one rule must precede it.
  The column of `TASKS` is computed in cells.
- Parts: summary = rows between the last two rules; sidebar = left of
  the `TASKS` column under the last rule, kept when at least
  `MIN_SIDE` = 8 wide; processes = the rest under the last rule (full
  width without sidebar).
- `detect` 0.9; `segment`: title block above the first rule, each rule
  row, summary, sidebar, processes. `chrome` (whole): everything above
  the first row under the last rule. `frame_key`:
  `glances:summary|sidebar|processes`. All parts are monitors.

### agent-tui (`plugins/tui-support/agent-tui`)

The family of coding-agent TUIs: a transcript scrolling above a prompt
box pinned at the bottom. No program name is matched.

- `prompt_top(pane)` (pane `h >= 4`) searches the lower two thirds
  (rows `>= h/3`); `min` = 60 % of the pane width:
  1. heavy-edge panel (opentui style): the lowest row starting with
     `╹` followed by at least 8 `▀`, with at least 2 rows of `┃` at the
     same column above it; the panel top is the answer;
  2. else, upward: a box top (`╭`/`┌` … `╮`/`┐`, `>= min` chars) or a
     rule (only `─`, `━`, `═`, `>= min` chars), followed by a prompt
     row (after `│` and spaces, starts with `>`, `❯` or `›`), closed
     within 12 rows by a box bottom (`╰`/`└` … `╯`/`┘`) or another rule.
- `detect`: 0.8 when found. `chrome`: `bottom` = from the prompt top
  to the pane bottom (box and footer). No key, no segment.

## Adding a preset

1. Create `plugins/tui-support/<name>/` with `Cargo.toml`
   (`name = "ptyrc-tui-<name>"`, workspace version/edition/licence,
   deps `ptyrc-core`, `ptyrc-vt`, optional `regex`) and `src/lib.rs`
   starting with the SPDX header ([[conventions]]).
2. Implement `TuiSupport`. Recognise from the grid (text, attributes,
   backdrop) and `title`; return 0.0 fast on anything else (presets
   run on every pane at each detection).
3. If the program has internal panes, implement `segment` and make
   every other method accept both the whole area and each of its parts
   by recomputing the look on `pane.area` (pattern `part()` in
   ranger/htop/glances).
4. Mark self-repainting panes `Tuning { monitor: true, .. }`; return
   `Chrome::default()` for them so no chrome is learned.
5. Register: add the path dependency to `rust/ptyrc-cli/Cargo.toml` and
   insert `Box::new(...)` in `tui_support()` at the right precedence.
6. Tests: unit tests in `lib.rs` with `Grid::from_lines` or a `Vt`
   fed ANSI; real captures as `.ans` (`ptyrc text --ansi`); a tape via
   `scripts/record-tapes.sh` ([[tapes-hands]], [[scripts]]); a check
   in `scripts/e2e-tuis.sh`. A negative test (a shell screen) is the
   rule.
7. Measure: several presets carry an ignored `bench` test (`cargo test
   --release -p ptyrc-tui-<name> bench -- --ignored --nocapture`)
   printing `detect` + `chrome` cost on 80x24, 200x50, 300x80.

## Tests

- Unit: `tmux` (`status_line`, `not_tmux`), `vim` (`detects_and_hints`,
  `top_without_numbers`, `window_of_a_split`, `tab_line_is_top_chrome`,
  `plain_text_is_not_vim`), `htop` (`main_screen`, `other_screens`,
  `nested`), `glances` (`main_screen`, `not_glances`, `no_sidebar`),
  `agent-tui` (`rounded_box`, `rules`, `heavy_edge_panel`,
  `shell_is_not`), `ranger` in `tests/screens.rs`.
- Composition: `tmux/tests/compose.rs` (`vim_splits_after_a_window_switch`)
  runs `Frames` with the tmux and vim presets (vim is a dev-dependency).
- Recorded sessions: `rust/ptyrc-cli/tests/tapes/{less,vim,htop,ranger,tmux}.tape`
  and `.snap`, checked by `rust/ptyrc-cli/tests/tapes.rs`.
- Live: `scripts/e2e-tuis.sh [htop less man tmux ranger nested glances opencode]`.
- Core fakes: `rust/ptyrc-core/src/frames/tests.rs` implements test
  presets (`Fake`, `Declared`, `Halves`, `Miller`, `Stack`, `Host`...).

## Divergences

- `agent-tui/src/lib.rs`: the `bench` test's ignore message says
  `cargo test ... -p ptyrc-tui-agent-tui`; the package is
  `ptyrc-tui-agent`.

## See also

- [[plugin-api]] — the traits and `PaneView` in full
- [[frames]], [[frames-dynamic]] — the frame model that consumes presets
- [[tmux]] — `ptyrc tmux` and the server half of the tmux crate
- [[draw-ext]] — the other plugin family
- [[tapes-hands]] — tapes used to test presets
