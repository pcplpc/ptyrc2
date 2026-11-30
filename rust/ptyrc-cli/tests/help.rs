// SPDX-License-Identifier: GPL-3.0-or-later
//! The help of every verb fits 80 columns, `-h` as `--help`; the note
//! after its options, one line.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_ptyrc");
const WIDTH: usize = 80;

fn help(path: &[String], flag: &str) -> String {
    let out = Command::new(BIN).args(path).arg(flag).output().unwrap();
    assert!(out.status.success(), "ptyrc {} {flag}", path.join(" "));
    String::from_utf8(out.stdout).unwrap()
}

/// The verbs under `Commands:`.
fn verbs(text: &str) -> Vec<String> {
    let listed = text.lines().skip_while(|l| *l != "Commands:").skip(1);
    listed
        .take_while(|l| l.starts_with("  "))
        .filter_map(|l| l.split_whitespace().next())
        .filter(|v| *v != "help")
        .map(str::to_string)
        .collect()
}

/// The lines too long of `path` and of what is under it.
fn walk(path: &mut Vec<String>, long: &mut Vec<String>, seen: &mut usize) {
    // `app` and `python` hand their arguments to another program.
    if matches!(path.as_slice(), [v] if v == "app" || v == "python") {
        return;
    }
    *seen += 1;
    let short = help(path, "-h");
    let full = help(path, "--help");
    for (flag, text) in [("-h", &short), ("--help", &full)] {
        for line in text.lines().filter(|l| l.chars().count() > WIDTH) {
            long.push(format!("ptyrc {} {flag}: {line}", path.join(" ")));
        }
    }
    // A note after the options: a line, no more (the root: its flow).
    let note = full.lines().skip_while(|l| !l.contains("--json")).skip(1);
    if !path.is_empty() && note.filter(|l| !l.is_empty()).count() > 1 {
        long.push(format!("ptyrc {}: a note of several lines", path.join(" ")));
    }
    for verb in verbs(&full) {
        path.push(verb);
        walk(path, long, seen);
        path.pop();
    }
}

#[test]
fn eighty_columns() {
    let (mut long, mut seen) = (Vec::new(), 0);
    walk(&mut Vec::new(), &mut long, &mut seen);
    assert!(seen > 60, "{seen} verbs walked");
    assert!(
        long.is_empty(),
        "over {WIDTH} columns:\n{}",
        long.join("\n")
    );
}
