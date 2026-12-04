// SPDX-License-Identifier: GPL-3.0-or-later
//! `confetti <verb>`: every verb of `ptyrc`.

use clap::{Parser, Subcommand};
use ptyrc_cli::{Common, Program, dispatch, exit};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "confetti",
    version,
    about = "The app terminal",
    after_help = START_HERE
)]
struct Cli {
    #[command(flatten)]
    common: Common,
    #[command(subcommand)]
    verb: Verb,
}

/// The main flow, after the options of `confetti --help`.
const START_HERE: &str = "\
`auto`: the session typed in last. Without -s nor $PTYRC_SESSION: the only one.

Start here:
  confetti run vim         wrap a program
  confetti app bricks      from another terminal: an app on its screen
  ctrl+t ctrl+t            inside: the menu of the apps
  confetti store ls -a     the apps of the store
  confetti store add NAME  install one";

#[derive(Subcommand)]
enum Verb {
    #[command(flatten)]
    Lib(ptyrc_cli::Verb),
}

struct Confetti;

impl Program for Confetti {
    fn name(&self) -> &'static str {
        "confetti"
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let Verb::Lib(verb) = cli.verb;
    exit(&Confetti, verb.driver(), || {
        dispatch(&Confetti, cli.common, verb)
    })
}
