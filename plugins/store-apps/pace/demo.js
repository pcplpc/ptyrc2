// SPDX-License-Identifier: GPL-3.0-or-later
// The typist of `--demo`: no key read, no screen, no storage. A pace
// that drifts, a pause of 3 s every 23; the words of `WORDS`, as often
// as their weight, each counted as it ends; half an hour typed before.

import { SPAN } from "./pace.js";

/** The words typed, and their weights. */
export const WORDS = [
  ["function", 9], ["return", 7], ["window", 5], ["render", 5], ["widget", 4], ["string", 4],
  ["border", 3], ["period", 3], ["canvas", 2], ["sprite", 2], ["select", 2], ["column", 1],
];
const FLAT = WORDS.flatMap(([w, n]) => Array(n).fill(w)); // 47, prime

/** The `i`th word typed. */
export const word = (i) => FLAT[(i * 7) % FLAT.length];

/** Keys a second at session second `t` (negative: before the start). */
export function speed(t) {
  if ((((t % 23) + 23) % 23) >= 20) return 0;
  return (5.5 + 2.5 * Math.sin(t / 5) + 1.2 * Math.sin(t / 1.7)) * (0.7 + 0.3 * Math.sin(t / 200));
}

export class Typist {
  constructor() {
    this.t = 0;
    this.frac = 0;
    this.typed = 0; // keys of the word under way
    this.n = 0; // words ended
  }

  /** `meter` and `board` given the half hour before session second 0,
   * a step a second. */
  history(meter, board) {
    this.t = -SPAN;
    for (let t = 1 - SPAN; t <= 0; t++) {
      const [n, ended] = this.step(t);
      meter.add(t, n);
      for (const w of ended) board.add(w, w, t);
    }
  }

  /** To session second `t`: `[keys, words ended]`. */
  step(t) {
    this.frac += Math.max(0, t - this.t) * speed(t);
    this.t = Math.max(this.t, t);
    const keys = Math.floor(this.frac);
    this.frac -= keys;
    this.typed += keys;
    const ended = [];
    while (this.typed > word(this.n).length) {
      this.typed -= word(this.n).length + 1;
      ended.push(word(this.n++));
    }
    return [keys, ended];
  }
}
