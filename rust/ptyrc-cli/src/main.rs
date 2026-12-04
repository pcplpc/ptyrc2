// SPDX-License-Identifier: GPL-3.0-or-later
//! `ptyrc <verb>`.

use clap::Parser;
use ptyrc_cli::{Common, Ptyrc, Verb, dispatch, exit};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "ptyrc",
    version,
    about = "The pty remote controller",
    after_help = START_HERE
)]
struct Cli {
    #[command(flatten)]
    common: Common,
    #[command(subcommand)]
    verb: Verb,
}

/// The main flow, after the options of `ptyrc --help`.
const START_HERE: &str = "\
`auto`: the session typed in last. Without -s nor $PTYRC_SESSION: the only one.

Start here:
  ptyrc run vim         wrap a program
  ptyrc app bricks      from another terminal: an app on its screen
  ctrl+t ctrl+t         inside: the menu of the apps
  ptyrc store ls -a     the apps of the store
  ptyrc store add NAME  install one";

fn main() -> ExitCode {
    let cli = Cli::parse();
    exit(&Ptyrc, cli.verb.driver(), || {
        dispatch(&Ptyrc, cli.common, cli.verb)
    })
}
