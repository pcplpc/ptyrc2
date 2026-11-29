// SPDX-License-Identifier: GPL-3.0-or-later
// The repository of `--demo`: invented, no git run. A step each 2 s,
// 8 to a turn: three files changed one by one, staged, committed, the
// commit pushed.

/** Epoch seconds of the start: 2027-01-15, a Friday. */
export const EPOCH = 1800000000;
const MIN = 60;
const HOUR = 3600;
const DAY = 86400;

const COMMITS = [
  ["4c1e9a2", 25 * MIN, "Mara", "pond: ripples fade at the edges", ["HEAD -> main", "origin/main"], ["*"]],
  ["9b7f310", 3 * HOUR, "Theo", "Merge branch 'lilies'", [], ["*", "|\\"]],
  ["e02d5c8", 5 * HOUR, "Theo", "lilies: open at dawn, close at dusk", ["lilies"], ["| *", "|/"]],
  ["71aa4f6", DAY, "Mara", "fish: a slower turn", ["tag: v0.3"], ["*"]],
  ["3f9e0b1", 2 * DAY, "Ines", "readme: how to feed them", [], ["*"]],
  ["c8d2e47", 4 * DAY, "Mara", "pond: first water", [], ["*"]],
];

const FILES = ["src/pond.rs", "src/fish.rs", "README.md"];

/** The pulse: commits a day, 16 weeks, invented. */
const DAYS = Array.from({ length: 112 }, (_, i) => ((i * 7) % 11) % 5 + (i % 7 === 5 || i % 7 === 6 ? 0 : (i * 3) % 4));

/** The repository at step `k` (0..7) of the turn, `t` session seconds. */
export function sample(k, t) {
  const now = EPOCH + t;
  const edited = Math.min(k, 3);
  const staged = k < 4 ? 0 : k === 4 ? 1 : 3;
  const committed = k >= 6;
  const pushed = k >= 7;
  const changes = committed ? [] : FILES.slice(0, edited).map((path, i) => ({ kind: i < staged ? "staged" : "unstaged", code: "M", path, added: null, deleted: null }));
  changes.push({ kind: "untracked", code: "?", path: "notes.txt", added: null, deleted: null });
  const counts = { staged: 0, unstaged: 0, untracked: 0, conflict: 0 };
  for (const c of changes) counts[c.kind] += 1;
  const log = COMMITS.map(([oid, ago, author, subject, refs, graph]) => ({ oid, at: EPOCH - ago, author, subject, refs: [...refs], graph }));
  if (committed) {
    log[0].refs = pushed ? [] : ["origin/main"];
    log.unshift({ oid: "a5b3d90", at: EPOCH + 16 * Math.floor(t / 16) + 12, author: "Mara", subject: "pond, fish: the evening light", refs: pushed ? ["HEAD -> main", "origin/main"] : ["HEAD -> main"], graph: ["*"] });
  }
  const ahead = committed && !pushed ? 1 : 0;
  const days = [...DAYS];
  days[days.length - 1] += committed ? 1 : 0;
  return {
    name: "pond",
    now,
    head: { oid: log[0].oid, branch: "main", upstream: "origin/main", ahead, behind: 0, gone: false, initial: false },
    changes,
    counts,
    state: "",
    state_since: null,
    dirty_since: changes.length > 1 ? now - 20 * MIN : null,
    log,
    days,
    stashes: [{ n: 0, at: EPOCH - 2 * DAY, subject: "WIP on main: 3f9e0b1 readme: how to feed them" }],
    branches: [
      { name: "main", current: true, at: log[0].at, upstream: "origin/main", ahead, behind: 0, gone: false, subject: log[0].subject },
      { name: "lilies", current: false, at: EPOCH - 5 * HOUR, upstream: "origin/lilies", ahead: 0, behind: 0, gone: false, subject: "lilies: open at dawn, close at dusk" },
    ],
    worktrees: [],
  };
}

/** A fake `call` of `probe.git` on `sample`, the step its stamp;
 * `clock()`: session ms. */
export function demo(clock = () => Date.now()) {
  return (method, params) => {
    const t = clock() / 1000;
    const k = Math.floor(t / 2) % 8;
    const stamp = `demo-${Math.floor(t / 2)}`;
    if (params?.since === stamp) return { unchanged: true };
    return { repo: sample(k, t), stamp };
  };
}
