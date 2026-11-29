// SPDX-License-Identifier: GPL-3.0-or-later
// The machine of `--demo`: invented, nothing probed. Load, memory and
// the network drift with session time; at each step of 2 s a port
// opens or closes, a login comes or goes, a disk fills by 1 %, then
// is emptied. Addresses of the documentation ranges (RFC 5737, 3849).

const GB = 1024 ** 3;
/** Epoch seconds of the start: 2027-01-15. */
export const EPOCH = 1800000000;

const wave = (t, p, phase = 0) => 0.5 + 0.5 * Math.sin((2 * Math.PI * t) / p + phase);

function glance(t) {
  const cores = [0, 1, 2, 3, 4, 5, 6, 7].map((i) => 0.1 + 0.75 * wave(t, 5 + i, i));
  const cpu = cores.reduce((a, b) => a + b, 0) / cores.length;
  const procs = [
    [4123, "cargo", 2.4 * wave(t, 9), 410e6],
    [3877, "rust-analyzer", 0.6 + 0.3 * wave(t, 5), 1.3e9],
    [2210, "node", 0.3 * wave(t, 6, 1), 260e6],
    [912, "postgres", 0.12 + 0.05 * wave(t, 4), 180e6],
    [3301, "vim", 0.02, 24e6],
  ];
  return {
    cpu,
    cores,
    load: [1.2 + 2 * cpu, 1.1 + 1.5 * cpu, 0.9 + cpu].map((x) => Math.round(x * 100) / 100),
    memory: { total: 32 * GB, available: (14 - 3 * wave(t, 11)) * GB, swap_total: 8 * GB, swap_free: 7.2 * GB },
    uptime: 1234567 + t,
    rx: 2.4e6 * wave(t, 6) + 1e4,
    tx: 6e5 * wave(t, 8, 2) + 4e3,
    top: procs.sort((a, b) => b[2] - a[2]).map(([pid, name, c, mem]) => ({ pid, name, cpu: c, mem })),
  };
}

function logins(t, step) {
  const now = EPOCH + t;
  const seats = [
    { user: "ada", origin: "tmux", ttys: ["pts/1", "pts/2"], login: EPOCH - 9000, idle: t % 7, what: "vim" },
    { user: "ben", origin: "198.51.100.7", ttys: ["pts/4"], login: EPOCH - 2400, idle: 40 + t, what: "htop" },
  ];
  if (step % 2) seats.push({ user: "cleo", origin: "203.0.113.42", ttys: ["pts/6"], login: now - 4, idle: 1, what: "bash" });
  return { now, seats };
}

function listeners(step) {
  const out = [
    { addr: "*", port: 22, user: "root", process: "sshd" },
    { addr: "*", port: 80, user: "www-data", process: "nginx" },
    { addr: "2001:db8::1", port: 443, user: "www-data", process: "nginx" },
  ];
  if (step % 2 === 0) out.push({ addr: "0.0.0.0", port: 8080, user: "ada", process: "python3" });
  out.push({ addr: "192.0.2.10", port: 5432, user: "postgres", process: "postgres" });
  return out;
}

function disks(step) {
  const fill = 0.62 + 0.01 * (step % 12);
  return [
    { point: "/", device: "/dev/nvme0n1p2", size: 200 * GB, used: fill * 200 * GB, free: (1 - fill) * 200 * GB },
    { point: "/boot", device: "/dev/nvme0n1p1", size: 0.5 * GB, used: 0.15 * GB, free: 0.35 * GB },
    { point: "/srv/backup", device: "/dev/sda1", size: 2000 * GB, used: 820 * GB, free: 1180 * GB },
  ];
}

/** The answer of `probe.system` for `parts` at session second `t`. */
export function sample(parts, t) {
  const step = Math.floor(t / 2);
  const all = { glance: () => glance(t), logins: () => logins(t, step), listeners: () => listeners(step), disks: () => disks(step) };
  return Object.fromEntries(parts.filter((p) => p in all).map((p) => [p, all[p]()]));
}

/** A fake `call` of `probe.system` on `sample`; `clock()`: session ms. */
export function demo(clock = () => Date.now()) {
  return (method, params) => sample(params?.parts ?? [], clock() / 1000);
}
