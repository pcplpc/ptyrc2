// SPDX-License-Identifier: GPL-3.0-or-later
//! `confetti` has every verb of `ptyrc`.

use clap::Subcommand;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_confetti");

/// The verbs under `Commands:` of a `--help`.
fn listed(text: &str) -> Vec<String> {
    let lines = text.lines().skip_while(|l| *l != "Commands:").skip(1);
    lines
        .take_while(|l| l.starts_with("  "))
        .filter_map(|l| l.split_whitespace().next())
        .filter(|v| *v != "help")
        .map(str::to_string)
        .collect()
}

#[test]
fn every_verb_of_ptyrc() {
    let out = Command::new(BIN).arg("--help").output().unwrap();
    assert!(out.status.success());
    let confetti = listed(&String::from_utf8(out.stdout).unwrap());
    let ptyrc = ptyrc_cli::Verb::augment_subcommands(clap::Command::new("ptyrc"));
    let ptyrc: Vec<&str> = ptyrc.get_subcommands().map(|c| c.get_name()).collect();
    assert!(ptyrc.len() > 25, "{ptyrc:?}");
    let missing: Vec<_> = ptyrc
        .iter()
        .filter(|v| !confetti.iter().any(|c| c == *v))
        .collect();
    assert!(missing.is_empty(), "not in `confetti --help`: {missing:?}");
}

#[test]
fn a_failure_is_named_confetti() {
    let out = Command::new(BIN)
        .args(["-s", "no-such-session", "text"])
        .env_remove("PTYRC_SESSION")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.starts_with("confetti: "), "{err}");
}
