> This file was written by a human. The project uses generative coding.

# `ptyrc2` - the pty remote controller

Wrap your favorite tools in a terminal driver that can customize what you see:

![main-demo](doc/main.gif)

This can drive anything that fits in a terminal, like
[selenium](https://www.selenium.dev/) can drive anything in a browser.

This started as [`ptyrc`](https://github.com/pcplpc/ptyrc) — a wrapper around
[`pty`](https://docs.python.org/3/library/pty.html) made by human hands.
Now rebuild by the machine.

See [`GALLERY.md`](GALLERY.md) for more examples.

## Usage

Wrap any application with `ptyrc` as follows:

```sh
ptyrc run vim ~/.vimrc
```

Then attach an application to it:

```sh
ptyrc app bricks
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

To skip the (heavy, experimental) WebAssembly client runner:

```sh
# or: bash scripts/install.sh --light
just install --light
```

Tested on Linux with:

 - a Rust toolchain and [uv](https://docs.astral.sh/uv/);
 - optional [just](https://just.systems); `clang`+`lld` (LLVM 19+).

Use `just uninstall` to remove the install.

To try it without installing anything outside the clone:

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
