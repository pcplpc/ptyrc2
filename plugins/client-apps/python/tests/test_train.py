# SPDX-License-Identifier: GPL-3.0-or-later
"""`train`: the way, the scene without a driver, the widget on one."""

from __future__ import annotations

import itertools
import math
from dataclasses import replace
from datetime import datetime

import pytest
from ptyrc import Pilot
from ptyrc_apps import _sky, train
from ptyrc_apps._canvas import Half, hexa, mix, xterm
from ptyrc_apps._strip import Pointer
from ptyrc_apps.train import CYCLE, PACE, Trip

from .test_window import check, pixels, running

NOON = datetime(2026, 7, 20, 12, 30)
NIGHT = datetime(2026, 7, 20, 23, 30)
ALL = Trip(seed=4, land=True, poles=True, events=True, seasons=True, weather="day")


def cycle(trip: Trip, what: str | None) -> int:
    """The first cycle of `trip` with the event `what`."""
    return next(k for k in range(200) if train.event(trip, k) == what)


def test_events() -> None:
    assert all(train.event(Trip(seed=4), k) is None for k in range(100))
    drawn = [train.event(ALL, k) for k in range(300)]
    assert set(drawn) == {*train.EVENTS, None}
    assert drawn == [train.event(ALL, k) for k in range(300)]
    assert drawn != [train.event(replace(ALL, seed=5), k) for k in range(300)]
    assert 0.05 < drawn.count(None) / 300 < 0.3


def test_dist() -> None:
    bare = Trip(seed=4)
    assert train.dist(bare, 0) == 0 and train.dist(bare, -5) == 0
    assert train.dist(bare, 1000) == pytest.approx(1000 * PACE)
    # It never goes back, and never faster than its pace.
    steps = [train.dist(ALL, t / 4) for t in range(int(40 * CYCLE))]
    gaps = [b - a for a, b in itertools.pairwise(steps)]
    assert min(gaps) >= 0 and max(gaps) <= PACE / 4 + 1e-6
    # At a station it stops, for `STAND` seconds.
    start = cycle(ALL, "station") * CYCLE + train.WHEN
    halt = start + train.BRAKE
    assert train.dist(ALL, halt) == train.dist(ALL, halt + train.STAND)
    assert train.dist(ALL, halt - 0.5) < train.dist(ALL, halt)
    assert train.dist(ALL, halt + train.STAND + 0.5) > train.dist(ALL, halt)
    lost = train.BRAKE + train.STAND
    after = (cycle(ALL, "station") + 1) * CYCLE
    assert train.dist(ALL, after) - train.dist(ALL, start) == pytest.approx(
        PACE * (after - start - lost)
    )
    # A long trip costs no deep recursion.
    assert train.dist(ALL, 30000 * CYCLE) > 0


@pytest.mark.parametrize("line", train.LINES)
@pytest.mark.parametrize("trip", [Trip(seed=4), ALL], ids=["bare", "all"])
def test_fits(line: str, trip: Trip) -> None:
    trip = replace(trip, line=line)
    for w, h in (*train.SIZES, (1, 1), (5, 2), (70, 16)):
        for hour in range(0, 24, 4):
            when = NOON.replace(hour=hour)
            rows = train.scene(w, h, when, 41.3, trip)
            check(rows, w, h)
            assert rows == train.scene(w, h, when, 41.3, trip)  # pure


def test_it_goes() -> None:
    bare = Trip(seed=4)
    frames = [pixels(train.scene(48, 11, NOON, t / 10, bare)) for t in range(30)]
    assert len({tuple(f) for f in frames}) >= 25
    # The sky stands still; the verge runs.
    top = {tuple(f[:48]) for f in frames}
    low = {tuple(f[5 * 48 : 9 * 48]) for f in frames}
    assert len(top) == 1 and len(low) >= 15
    # The seconds of the time of the place change nothing.
    assert train.scene(48, 11, NOON, 3.0, bare) == train.scene(
        48, 11, NOON.replace(second=40), 3.0, bare
    )
    assert train.scene(48, 11, NOON, 3.0, bare) != train.scene(48, 11, NIGHT, 3.0, bare)


def test_options_add() -> None:
    bare = Trip(seed=4)
    seen = {tuple(pixels(train.scene(48, 11, NOON, 5.0, bare)))}
    for more in (
        {"land": True},
        {"poles": True},
        {"weather": "rain"},
        {"line": "alps"},
        {"deep": True},
    ):
        seen.add(tuple(pixels(train.scene(48, 11, NOON, 5.0, replace(bare, **more)))))
    assert len(seen) == 6
    winter = NOON.replace(month=1)
    assert train.scene(48, 11, winter, 0.0, bare) != train.scene(
        48, 11, winter, 0.0, replace(bare, seasons=True)
    )
    check(train.scene(48, 11, NOON, 0.0, replace(ALL, deep=True)), 48, 11, deep=True)


def test_wires() -> None:
    trip = replace(ALL, weather="clouds", events=False)
    off = replace(trip, poles=False)
    wood = xterm(train._sky.at(NOON, 47.0, 0.25).shade((92, 66, 44)))
    glyphs = 0
    for step in range(0, 240, 7):
        t = step / train.FPS
        a = pixels(train.scene(48, 11, NOON, t, trip))
        b = pixels(train.scene(48, 11, NOON, t, off))
        for i, (new, old) in enumerate(zip(a, b, strict=True)):
            if new == old or wood in new[1:]:
                continue
            assert i < 6 * 48  # in the sky
            # Always braille, unbroken; on a cell of one colour, that
            # colour behind it.
            assert 0x2800 < ord(new[0]) < 0x2900, (step, i)
            assert old[0] != " " or new[2] == old[2], (step, i)
            glyphs += 1
    assert glyphs > 1000
    # A thing by the glass hides them; a cell of two colours takes their mean.
    half = Half(4, 2)
    sky, leaf, cloud = (90, 120, 230), (0, 90, 0), (240, 240, 240)
    half.fill(sky)
    half.set(3, 1, cloud)
    strung = [(x, 0, 0x09, sky, cloud if x == 3 else sky) for x in range(4)]
    half.set(1, 0, leaf)
    train._string(half, train._sky.at(NOON), strung)
    assert sorted(half.over) == [(0, 0), (2, 0), (3, 0)]
    assert half.over[0, 0][2] == sky and half.px[0][1] == leaf
    grey = mix(sky, cloud, 0.5)
    assert half.over[3, 0][2] == grey and half.px[0][3] == half.px[1][3] == grey
    # One wire: a dot a column of dots.
    half = Half(48, 11)
    sky = train._sky.at(NOON)
    verge = train.land("plain", 0, 22, False)[1][-1]
    strung = train._wires(half, sky, 0.0, verge)
    assert sum(bits.bit_count() for _, _, bits, _, _ in strung) == 96
    # The cells it may cross: one colour where their pixels are near.
    half = Half(2, 11)
    half.fill(sky.colour(0.5, 0.5))
    near, far = (100, 100, 200), (240, 240, 240)
    for y, c in ((2, near), (3, mix(near, (0, 0, 0), 0.05)), (4, far)):
        half.set(0, y, c)
    train._cells(half.px, 11)
    assert half.px[2][0] == half.px[3][0] and half.px[4][0] != half.px[5][0]
    # The poles stand on the verge: they go by at its pace, a pixel a frame.
    bare = replace(trip, land=False, deep=True)
    wood = hexa(train._sky.at(NOON, 47.0, 0.25).shade((92, 66, 44)))

    def poles(t: float) -> list[int]:
        row = pixels(train.scene(48, 11, NOON, t, bare))[3 * 48 : 4 * 48]
        return [x for x, (_, _, bg) in enumerate(row) if bg == wood]

    first = poles(2.0)
    assert first and poles(2.0 + 5 / train.FPS) == [x - 5 for x in first if x >= 5]


def test_planes() -> None:
    """A lit window is not seen through what is nearer."""
    trip = replace(ALL, weather=None, events=False, poles=False, deep=True)
    lamp = hexa(train.LAMP)
    lit = hidden = 0
    for step in range(0, 1500, 3):
        t = step / train.FPS
        cells = colours(train.scene(48, 11, NIGHT.replace(hour=21), t, trip))
        rows = [cells[i * 48 : (i + 1) * 48] for i in range(11)]
        for y in range(1, 10):
            for x in range(1, 47):
                if rows[y][x] != lamp:
                    continue
                lit += 1
                # A lamp alone in the dark crown of a tree by the glass.
                around = {rows[y + j][x + i] for j in (-1, 1) for i in (-1, 0, 1)}
                hidden += len(around) == 1
    assert lit > 50 and hidden == 0


def test_random(capsys: pytest.CaptureFixture[str]) -> None:
    args = ["--print", "34x8", "-a", "-r", "--seed", "11"]
    assert train.main(args) == 0
    first = capsys.readouterr().out
    assert train.main(args) == 0
    assert capsys.readouterr().out == first
    seen = {first}
    for seed in range(12, 20):
        assert train.main([*args[:-1], str(seed)]) == 0
        seen.add(capsys.readouterr().out)
    assert len(seen) == 9
    assert train.main(["--print", "34x8", "-r", "--line", "alps", "--after", "5"]) == 0
    capsys.readouterr()


def colours(rows: train.Rows) -> list[str]:
    """The background of each cell, `deep`, row by row."""
    return [run["bg"] for row in rows for run in row for _ in run["t"]]


def grid(rows: train.Rows) -> list[list[str]]:
    flat = colours(rows)
    return [flat[i : i + 48] for i in range(0, len(flat), 48)]


def test_tunnel() -> None:
    trip = replace(ALL, weather=None, deep=True)
    start = cycle(trip, "tunnel") * CYCLE + train.WHEN
    mouth = start + train.approach(22) / PACE  # when it comes in sight
    wall = {hexa(train.MORTAR), hexa(train.DARK)}
    inside = train.scene(48, 11, NOON, mouth + 4.0, trip)
    assert wall <= set(colours(inside)) and len(set(colours(inside))) > 8
    # No sky in it: the same by day and by night, and no rain.
    assert inside == train.scene(48, 11, NIGHT, mouth + 4.0, trip)
    wet = train.scene(48, 11, NOON, mouth + 4.0, replace(trip, weather="rain"))
    assert wet == inside
    # The wall goes by, two pixels a frame.
    a = grid(inside)
    b = grid(train.scene(48, 11, NOON, mouth + 4.0 + 1 / train.FPS, trip))
    assert all(a[y][2:] == b[y][:-2] for y in range(11)) and a != b
    before = colours(train.scene(48, 11, NOON, start - 1.0, trip))
    after = train.scene(48, 11, NOON, mouth + train.SPAN["tunnel"] + 5, trip)
    assert not wall & set(before) and not wall & set(colours(after))
    # A cutting rises first, from the right; then the mouth.
    rising = grid(train.scene(48, 11, NOON, mouth - 0.3, trip))
    sky = grid(train.scene(48, 11, NOON, start - 1.0, trip))[0][47]
    assert rising[0][0] == sky and rising[0][47] != sky
    assert not wall & {c for row in rising for c in row}
    entering = grid(train.scene(48, 11, NOON, mouth + 0.9, trip))
    assert wall & {row[47] for row in entering}
    assert not wall & {row[0] for row in entering}


def test_station() -> None:
    trip = replace(ALL, weather=None, deep=True)
    k = cycle(trip, "station")
    halt = k * CYCLE + train.WHEN + train.BRAKE
    stone = hexa(train.STONE)
    standing = train.scene(48, 11, NOON, halt + 1, trip)
    assert standing == train.scene(48, 11, NOON, halt + train.STAND - 1, trip)
    assert all(run["bg"] == stone for run in standing[-1])  # the platform
    assert standing != train.scene(48, 11, NOON, halt - 3, trip)
    far = train.scene(48, 11, NOON, k * CYCLE + 2.0, trip)
    assert not any(run["bg"] == stone for row in far for run in row)
    # No pole along the platform.
    dots = sum(0x2800 < ord(c) < 0x2900 for c, _, _ in pixels(standing))
    assert dots == 0


def test_other_train() -> None:
    trip = replace(ALL, weather=None, deep=True)
    k = cycle(trip, "train")
    start = k * CYCLE + train.WHEN
    coat = hexa(train.LIVERY[k % len(train.LIVERY)])
    passing = grid(train.scene(48, 11, NOON, start + 1.5, trip))
    assert passing[8].count(coat) > 24  # its side fills the glass
    assert coat not in passing[0]  # the land over its roof
    # It goes by `RUSH` pixels a frame, all of a piece.
    then = grid(train.scene(48, 11, NOON, start + 1.5 + 1 / train.FPS, trip))
    assert all(passing[y][6:] == then[y][:-6] for y in range(3, 11))
    lamp = hexa((255, 246, 206))  # its head, first
    first = colours(train.scene(48, 11, NOON, start + 2 / train.FPS, trip))
    assert lamp in first and first.count(coat) < 48
    long = (48 + train.CAR * train.CARS) / (train.RUSH * train.FPS)
    for t in (start - 1, start + long + 0.1):
        assert coat not in colours(train.scene(48, 11, NOON, t, trip))
    assert coat in colours(train.scene(48, 11, NOON, start + long - 0.2, trip))


def test_bridge() -> None:
    trip = replace(ALL, weather=None, deep=True)
    start = cycle(trip, "bridge") * CYCLE + train.WHEN
    iron = hexa(train.IRON)
    mid = start + train.SPAN["bridge"] / 2 + 1
    on = train.scene(48, 11, NOON, mid, trip)
    assert grid(on)[0].count(iron) == 48  # the chord over it
    assert colours(on).count(iron) > 80
    # A river under it: what is under the far land is not the land's.
    land = train.scene(48, 11, NOON, start - 1, trip)
    assert not set(grid(on)[8]) & set(grid(land)[8])
    # No pole on it, no wire.
    assert not any(0x2800 < ord(c) < 0x2900 for c, _, _ in pixels(on))
    assert iron not in colours(land)
    gone = start + train.SPAN["bridge"] + 3
    assert iron not in colours(train.scene(48, 11, NOON, gone, trip))
    # The truss goes by with the banks, a pixel a frame.
    a, b = grid(on), grid(train.scene(48, 11, NOON, mid + 1 / train.FPS, trip))
    assert all(a[y][1:] == b[y][:-1] for y in (0, 10))


@pytest.mark.parametrize("what", train.EVENTS)
def test_events_fit(what: str) -> None:
    """Each event, as it comes, stays and goes, at every size."""
    trip = replace(ALL, weather="snow")
    start = cycle(trip, what) * CYCLE + train.WHEN
    for w, h in (*train.SIZES, (1, 1), (5, 2), (70, 16)):
        for step in range(34):
            for when in (NOON, NIGHT):
                check(train.scene(w, h, when, start - 1 + step * 0.9, trip), w, h)


def test_lit() -> None:
    """A window under the pointer is lit by day; elsewhere the scene
    is as without it."""
    clear = pixels(train.scene(48, 11, NOON, 2.0, ALL))
    lit = 0
    for y in range(11):
        for x in range(0, 48, 3):
            pointer = Pointer(lambda: 2.0, train.KEEP)
            pointer.move(x, y)
            got = pixels(train.scene(48, 11, NOON, 2.0, ALL, pointer))
            for i, c in enumerate(got):
                if c != clear[i]:
                    lit += 1
                    assert abs(i % 48 - x) <= 3 and abs(i // 48 - y) <= 2
    assert lit


def test_pair() -> None:
    """None before the pointer; in from the far side, round it; round
    where it was `KEEP` seconds; then out, and none."""
    now = [0.0]
    pointer = Pointer(lambda: now[0], train.KEEP)
    pair = train.Pair()

    def run(seconds: float) -> None:
        for _ in range(round(seconds * train.FPS)):
            now[0] += 1 / train.FPS
            pair.step(now[0], 48, 22, pointer)

    def near() -> bool:
        return all(math.hypot(b.x - 10.5, b.y - 11) < 6 for b in pair.birds)

    run(1)
    assert not pair.birds
    pointer.move(10, 5)
    run(1 / train.FPS)
    assert len(pair.birds) == 2 and all(b.x >= 48 for b in pair.birds)
    run(4)
    assert near()
    was = [(b.x, b.y) for b in pair.birds]
    run(0.5)
    assert any(math.hypot(b.x - x, b.y - y) > 1 for b, (x, y) in zip(pair.birds, was))
    pointer.leave()
    run(train.KEEP - 1)
    assert near()
    run(6)
    assert not pair.birds
    pointer.move(40, 2)
    run(1 / train.FPS)
    assert all(b.x < 0 for b in pair.birds) and abs(pair.birds[0].y - 5.5) < 0.5
    pair.step(now[0], 24, 12, pointer)
    assert len(pair.birds) == 2 and abs(pair.birds[0].y - 3) < 0.5


def test_birds() -> None:
    """A bird: its pixel and two wing tips, within a cell of it; dark
    by day, pale by night; none without a pair."""
    trip = Trip(seed=4, deep=True)
    pair = train.Pair()
    for when in (NOON, NIGHT):
        clear = pixels(train.scene(48, 11, when, 10.0, trip, None, pair))
        assert clear == pixels(train.scene(48, 11, when, 10.0, trip))
        for flap in range(4):
            pair.birds = [train.Bird(20.5, 9.2, flap=float(flap))]
            got = pixels(train.scene(48, 11, when, 10.0, trip, None, pair))
            changed = [(i % 48, i // 48) for i, c in enumerate(got) if c != clear[i]]
            assert len(changed) >= 2
            assert all(abs(x - 20) <= 1 and abs(y - 4) <= 1 for x, y in changed)
        pair.birds = []
    half = Half(4, 2)
    train.birds(half, None, _sky.at(NOON, 47.0))
    pair.birds = [train.Bird(-3.0, 40.0)]
    train.birds(half, pair, _sky.at(NOON, 47.0))
    assert half.rows() == Half(4, 2).rows()


def test_print(capsys: pytest.CaptureFixture[str]) -> None:
    assert train.main(["--print", "--seed", "3", "--at", "12:00"]) == 0
    out = capsys.readouterr().out.splitlines()
    assert len(out) == sum(h + 2 for _, h in train.SIZES)
    assert sum(line.count("╭") for line in out) == len(train.SIZES)
    args = ["--print", "34x8", "-a", "--seed", "3", "--at", "22:10", "--after", "30"]
    assert train.main(args) == 0
    first = capsys.readouterr().out
    assert first.count("\n") == 10 and "═" * 34 in first
    assert train.main(args) == 0
    assert capsys.readouterr().out == first
    assert train.main([*args, "--line", "coast", "--rgb"]) == 0
    assert "48;2;" in capsys.readouterr().out
    for bad in (["--line", "moon"], ["--print", "0x3"], ["--speed", "-1"]):
        with pytest.raises(SystemExit):
            train.main(bad)
    capsys.readouterr()


def test_app(session: Pilot) -> None:
    run = ["-s", session.session, "-a", "--seed", "3", "--after", "20"]
    info = running(
        session, "train", lambda: train.main(run, seconds=3), train.SIZES, "═"
    )
    assert info["title"] == ""
    assert session.widgets() == []
