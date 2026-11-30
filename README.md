> This file was written by a human. The project uses generative coding.

# `ptyrc2` - the pty remote controller

Wrap your favorite tools in a terminal driver that can customize what you see:

![main-demo](doc/main.gif)

This can by used to build "head-up displays" for your terminal:

![load-demo](doc/monitor-2.gif)

This started as [`ptyrc`](https://github.com/pcplpc/ptyrc) — a wrapper around
[`pty`](https://docs.python.org/3/library/pty.html) formerly made by hand.

## Usage

This can drive anything that fits in a terminal, like
[selenium](https://www.selenium.dev/) can drive anything in a browser.

Use `ptyrc run %cmd%` to wrap an application in a driver:

```sh
ptyrc run vim ~/.vimrc
```

Then attach an application to it:

```sh
ptyrc app confetti
```

This setups the following

    ptyrc driver      <-- socket -->  pilot app "confetti"    ²
    |
    vim ~/.vimrc    ¹

        ¹wrapped in a pseudo-terminal
        ²send drawings / read driver state

The `confetti` demo app adds confetti to your output:

![confetti-demo](doc/confetti-all.gif)

To see more examples:
 - in-build demo apps in [`GALLERY.md`](GALLERY.md);
 - online app store at [store.ptyrc.top](https://store.ptyrc.top)

Ask your agent to write

## Usage

Wrap any application with `ptyrc` as follows:

```sh
ptyrc run vim ~/.vimrc
```


Attach an existing `tmux` session by running `ptyrc tmux attach` inside.

Then use `ctrl+t ctrl+t` inside to manage the running driver and start clients:

![tutorial](doc/tutorial.gif)

You can also use `ptyrc python` to [pilot](doc/interact.gif) your terminal by
hand.

## Install from source

It's not published
on [crates.io](https://crates.io)
nor [PyPI](https://pypi.org).

Please install from source.

```sh
git clone https://github.com/pcplpc/ptyrc2
cd ptyrc2
just install
```

This builds and installs `ptyrc` into `~/.local/bin` for immediate use.

To skip the (experimental) WebAssembly runner:

```sh
# or: bash scripts/install.sh --light
just install --light
```

Tested on Linux with:

 - a Rust toolchain and [uv](https://docs.astral.sh/uv/);
 - optional [just](https://just.systems); `clang`+`lld` (LLVM 19+).

Use `just uninstall` to remove the install.

To try it without installing anything:

```sh
just run vim        # cargo build --release && uv sync, then ptyrc run vim
```

No official release is available.

## Development

You can use:

```sh
just test           # cargo test --workspace && uv run pytest
just lint           # clippy, rustfmt, ruff
```

Honestly, the codebase is full of slop,
contribute only *if you are fine with AI-generated code.*

You can still point your agent at it to write your own custom apps.

## License

This project uses `GPL-3.0-or-later` where applicable.

See `LICENSE.txt`
