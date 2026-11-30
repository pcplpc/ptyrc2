# SPDX-License-Identifier: GPL-3.0-or-later
"""`bricks`: the ball, the groups, the rackets and their shots, rules,
bonuses, the drawing."""

from __future__ import annotations

import random
import threading
import time
from collections.abc import Callable

from ptyrc import Pilot
from ptyrc_apps import APPS, _bricks, bricks
from ptyrc_apps.snake import walls_of

Box = tuple[int, int, int, int]
ROWS = ["", "  wall of words  ", "", "", "", "", "   another   one", *[""] * 13]
BOX = (10, 100, 70, 120)
WALLS = walls_of(ROWS, 10, 100)


def watch(pilot: Pilot, run: Callable[[], int], seen: Callable[[str], bool]) -> None:
    """Run the app in a thread; `seen` must hold on the host at some
    point, and the host must be clean once its sprites are gone."""
    status: list[int] = []
    thread = threading.Thread(target=lambda: status.append(run()))
    thread.start()
    ok = False
    while thread.is_alive():
        ok = ok or seen("\n".join(pilot.dump()["host"]))
        time.sleep(0.02)
    thread.join()
    assert status == [0]
    deadline = time.monotonic() + 3
    while pilot.sprites() and time.monotonic() < deadline:
        time.sleep(0.02)
    assert ok, "the app never showed"
    assert pilot.sprites() == []
    assert pilot.dump()["host"] == pilot.text()


def page(pilot: Pilot) -> None:
    """Words on the screen of the shell, and a pane to draw on."""
    lines = ("", "", "words in the way", "", "", "", "   more words here")
    text = "\\n".join(lines)
    pilot.send(f"clear; printf '{text}\\n'\n")
    pilot.wait_for("more words here", frame="raw")
    deadline = time.monotonic() + 4
    while not pilot.panes() and time.monotonic() < deadline:
        time.sleep(0.05)
    assert pilot.panes()


def checks(game: bricks.Game, box: Box, walls: set) -> None:
    """What holds after every step."""
    x0, y0, x1, y1 = box
    cells = [c for b in game.bricks(box) for c in b.cells]
    assert len(set(cells)) == len(cells) and not walls & set(cells)
    assert all(game.solid[c].y == c[1] for c in cells)
    rackets = [r for r in game.rackets if not r.dead]
    taken = [c for r in rackets for c in r.cells]
    assert len(set(taken)) == len(taken)  # never one on another
    assert not set(taken) & set(cells)  # nor on a brick; text is no obstacle
    assert all(x0 <= x < x1 and y0 <= y < y1 for x, y in taken)
    assert all(r.w in (bricks.SMALL, bricks.RACKET, bricks.WIDE) for r in rackets)
    assert len(game.balls) <= bricks.BALLS
    for ball in game.balls:
        assert x0 <= ball.at[0] < x1 and y0 <= ball.at[1] < y1
        assert ball.at not in walls and ball.at not in taken
        assert ball.fire or ball.at not in game.solid
        assert abs(ball.vy) == bricks.VY and abs(ball.vx) <= bricks.VX


def still(**kw: bool) -> bricks.Game:
    """A game that lays no group, serves no ball and never starts again."""
    game = bricks.Game(random.Random(1), **kw)
    game.spawn_due = game.serve_due = game.last = 10**9
    return game


def lay(game: bricks.Game, x: int, y: int, kind: str = "plain") -> bricks.Brick:
    game.serial += 1
    one = bricks.Brick(game.serial, x, y, kind, bricks.KINDS[kind][0])
    game._lay(one)
    return one


def shoot(game: bricks.Game, x: float, y: float, vy: float = -0.5) -> bricks.Ball:
    ball = bricks.Ball(99, x, y, 0.0, vy)
    game.balls = [ball]
    return ball


def test_fly() -> None:
    def hard(c: tuple[int, int]) -> bool:
        return c == (3, 0) or c[1] == 2

    # A free cell: it moves. A wall on the side: x is reversed, y goes on.
    assert bricks.fly(0.5, 0.5, 0.5, 0.5, hard)[:4] == (1.0, 1.0, 0.5, 0.5)
    x, y, vx, vy, hits = bricks.fly(2.5, 0.25, 0.9, 0.5, hard)
    assert (x, y, vx, vy) == (2.5, 0.75, -0.9, 0.5) and hits == [((3, 0), False)]
    # A floor: y is reversed, x goes on; the hit is flat.
    x, y, vx, vy, hits = bricks.fly(0.5, 1.75, 0.5, 0.5, hard)
    assert (x, y, vx, vy) == (1.0, 1.75, 0.5, -0.5) and hits == [((1, 2), True)]


def test_game() -> None:
    game = bricks.Game(random.Random(3))
    seen: dict[str, int] = {}
    for _ in range(1500):
        score = game.score[0]
        game.step(BOX, WALLS)
        checks(game, BOX, WALLS)
        assert len(game.rackets) == 1 and not game.fallers and not game.capsules
        assert all(b.kind == "plain" and b.lives == 1 for b in game.bricks(BOX))
        whats = [e[0] for e in game.events]
        for what in whats:
            seen[what] = seen.get(what, 0) + 1
        if "lost" in whats:
            assert game.score == [0]  # a ball out: back to 0
        else:
            # A brick: 10, and up to 10 more in a row with no racket.
            won, n = game.score[0] - score, whats.count("break")
            assert bricks.POINTS * n <= won <= 2 * bricks.POINTS * n
        assert ("combo" in whats) <= ("break" in whats)
    assert seen.keys() >= {"group", "break", "serve", "bounce", "combo"}
    assert seen["break"] >= 40 and game.best[0] >= 100
    assert "reset" not in seen  # bricks are broken: no need to start again
    # Same seed, same game.
    a, b = (bricks.Game(random.Random(9)) for _ in range(2))
    for _ in range(200):
        a.step(BOX, WALLS)
        b.step(BOX, WALLS)
        assert [(o.x, o.y) for o in a.balls] == [(o.x, o.y) for o in b.balls]
        assert [(r.x, r.y) for r in a.rackets] == [(r.x, r.y) for r in b.rackets]
        assert a.solid.keys() == b.solid.keys()


def test_groups() -> None:
    """Groups, one at a time. Where no large one fits, small ones, of 2
    or 3, far from each other, all over the view."""
    gaps = ("w" + " " * 9) * 8
    walls = walls_of([gaps if i % 2 else "words " * 13 for i in range(24)])
    box = (0, 0, 80, 24)
    game = bricks.Game(random.Random(5))
    laid = []
    for _ in range(2400):
        game.step(box, walls)
        checks(game, box, walls)
        new = [e[1] for e in game.events if e[0] == "group"]
        assert len(new) <= 1  # one at a time
        if new:
            laid.append(new[0])
            assert game.groups[-1].bricks == new[0] and not game.groups[-1].large
    assert len(laid) >= 40 and all(2 <= len(group) <= 3 for group in laid)
    assert all(
        abs(a.y - b.y) <= 1 and abs(a.x - b.x) <= 6 for g in laid for a in g for b in g
    )
    assert game.laid[0] >= 100 and game.laid[1] == 0
    sectors = {(4 * g[0].x // 80, 3 * g[0].y // 24) for g in laid}
    assert len(sectors) >= 9  # all over the view
    # The first ones are far from each other.
    first = [(g[0].x, g[0].y) for g in laid[:4]]
    assert all(
        abs(a[0] - b[0]) + 2 * abs(a[1] - b[1]) >= 12
        for i, a in enumerate(first)
        for b in first[:i]
    )
    # No room next to it: no group. A sealed row is no room.
    full = walls_of(["x" * 30, "", "x" * 30])
    game = bricks.Game(random.Random(1))
    for _ in range(40):
        game.step((0, 0, 30, 3), full)
    assert not game.solid and game._group((0, 0, 30, 4), full) == []


def test_bands() -> None:
    """A group goes near the top of the view, near its middle with two
    teams; elsewhere when there is no room."""
    box = (0, 0, 80, 24)
    pages = {
        "blank": [""] * 24,
        "lines": ["" if i % 4 == 3 else "words " * (2 + i % 5) for i in range(24)],
        "top": ["words " * 13 if i < 10 else "" for i in range(24)],
        "middle": ["words " * 13 if 6 <= i < 18 else "" for i in range(24)],
    }
    for name, page in pages.items():
        walls = walls_of(page)
        for teams in (1, 2):
            game = bricks.Game(random.Random(5), multiplayer=teams == 2)
            bands = [0, 0, 0]
            for _ in range(2400):
                game.step(box, walls)
                if any(e[0] == "group" for e in game.events):
                    ys = [b.y for b in game.groups[-1].bricks]
                    bands[int(3 * (sum(ys) / len(ys) + 0.5) / 24)] += 1
            liked, n = bands[teams - 1], sum(bands)
            assert n >= 10, (name, teams, bands)
            if name in ("blank", "lines"):
                assert 2 * liked > n, (name, teams, bands)
            elif (name, teams) == ("top", 1):  # the next band down
                assert bands[0] == 0 and 2 * bands[1] > n, bands
            elif (name, teams) == ("middle", 2):  # either side
                assert bands[1] == 0 and bands[0] and bands[2], bands


def test_walls() -> None:
    """Large groups: medium walls, a block, a row or a pile where the
    place is tight, now and then a big wall. Small ones only where no
    large one fits."""
    rows = {
        "blank": [""] * 24,
        "lines": ["" if i % 4 == 3 else "words " * (2 + i % 5) for i in range(24)],
        "dense": ["" if i % 6 == 5 else "words " * 12 for i in range(24)],
    }
    box = (0, 0, 80, 24)
    for name, page in rows.items():
        walls = walls_of(page)
        game = bricks.Game(random.Random(7), rules=name == "lines")
        shapes = set()
        for _ in range(2500):
            game.step(box, walls)
            if not any(e[0] == "group" for e in game.events):
                continue
            group = game.groups[-1]
            cells = [(b.x, b.y) for b in group.bricks]
            xs, ys = {x for x, _ in cells}, sorted({y for _, y in cells})
            if not group.large:
                assert len(cells) <= 3
                continue
            # A block: rows one under the other, bricks side by side,
            # a colour a row, a row whole; alone.
            wide, high = (max(xs) - min(xs)) // 3 + 1, len(ys)
            shapes.add((group.size, high, wide))
            assert ys == list(range(ys[0], ys[0] + high)) and len(cells) >= 4
            assert all((x - min(xs)) % 3 == 0 for x in xs)
            if group.size == 2:
                assert high in (3, 4) and wide in (6, 7, 8)
            else:
                assert (high, wide) in [
                    *[(2, w) for w in (3, 4, 5)],
                    *[(1, w) for w in (4, 5, 6)],
                    *[(h, 2) for h in (3, 4)],
                ]
            assert any(
                [x for x, y in cells if y == row]
                == list(range(min(xs), max(xs) + 1, 3))
                for row in (ys[0], ys[-1])
            )
            assert len({(b.y, b.color) for b in group.bricks}) == high
            around = {
                (x, y)
                for y in range(ys[0] - 1, ys[-1] + 2)
                for x in range(min(xs) - 2, max(xs) + 5)
            }
            mine = {c for b in group.bricks for c in b.cells}
            assert around & game.solid.keys() <= mine and not around & walls & mine
            more = 2 * (len(cells) - 3)  # two seconds a brick over three
            assert 50 + more <= (group.due - game.steps) / game.second <= 100 + more
            if name == "lines":
                assert all(b.kind in bricks.KINDS for b in group.bricks)
        small, big = game.laid
        assert big >= 60 and small <= big / 10, (name, small, big)
        if name == "blank":
            assert small == 0
        sizes = [size for size, _, _ in shapes]
        assert sizes.count(1) >= 3  # medium ones of several shapes, everywhere
        if name == "blank":  # room: every medium one is a wall, some are big
            assert sizes.count(2) >= 2
            assert all(h == 2 for size, h, _ in shapes if size == 1)
    # No room for a large one: small ones, no stall.
    gaps = ("w" + " " * 9) * 8
    walls = walls_of([gaps if i % 2 else "words " * 13 for i in range(24)])
    game = bricks.Game(random.Random(7))
    for _ in range(600):
        game.step(box, walls)
    assert game.laid[0] >= 40 and game.laid[1] == 0


def test_terrain() -> None:
    walls = walls_of(["", "", "  a line of words, long enough  "])
    box = (0, 0, 60, 20)
    game = bricks.Game(random.Random(2))
    game.step(box, walls)
    assert 4 <= len(game.bricks(box)) <= 25  # a wall at the first step
    for _ in range(40):
        game.step(box, walls)
    kept = {b.n: (b.x, b.y) for b in game.bricks(box)}
    assert game.groups
    # Scrolled away: what moves starts again there, groups are laid.
    far = (0, 500, 60, 520)
    for _ in range(60):
        game.step(far, set())
        checks(game, far, set())
    assert game.bricks(far) and game.balls and far[1] <= game.rackets[0].y < far[3]
    # And back: the bricks are where they were, until they are due.
    assert {b.n: (b.x, b.y) for b in game.bricks(box)} == kept
    # Text written on a brick: the brick is gone.
    one = game.bricks(box)[0]
    game.step(box, walls | {(one.x + 1, one.y)})
    assert one not in game.bricks(box) and (one.x, one.y) not in game.solid


def test_age() -> None:
    """A group goes 50 to 100 s after it is laid, dim a second before."""
    box = (0, 0, 60, 20)
    dues = set()
    for seed in range(6):
        game = bricks.Game(random.Random(seed), second=8)
        game.step(box, set())
        game.spawn_due = game.serve_due = game.last = 10**9
        (group,) = game.groups
        there = list(group.bricks)
        assert all(b.due == group.due for b in there)
        more = 2 * (len(there) - 3)  # two seconds more a brick over three
        assert (50 + more) * 8 < group.due <= 1 + (100 + more) * 8
        dues.add(group.due)
        seen = {}
        while game.steps < group.due:
            game.step(box, set())
            for what, *data in game.events:
                seen[what] = (game.steps, data[0])
            if game.steps < group.due:
                assert game.bricks(box) == there
        assert seen == {"fade": (group.due - 8, there), "gone": (group.due, there)}
        assert not game.solid and not game.groups and not game.bricks(box)
    assert len(dues) == 6


def test_reset() -> None:
    """30 s with no brick broken: all starts again, but the scores."""
    box = (0, 0, 60, 20)
    game = bricks.Game(random.Random(4), rules=True, bonuses=True, second=4)
    for _ in range(30):
        game.step(box, set())
    assert game.solid and game.balls
    game.rackets.append(bricks.Racket(77, 0, left=10**6))
    game.step(box, set())
    racket = game.rackets[0]
    game.serve_due = 10**9
    game.last, game.score, game.best = game.steps, [130], [200]
    seen = []
    for i in range(30 * 4):
        game.balls = []  # no ball: no brick broken
        game.capsules = [bricks.Capsule(88, 3, 3, "fast", rest=-99)]
        game.fallers = [bricks.Faller(89, 50, 2)]
        at = (racket.x, racket.y)
        game.step(box, set())
        if i == 118:
            there = game.bricks(box)
        seen += [(i, e) for e in game.events if e[0] in ("reset", "gone") and i == 119]
    # The bricks that were in the view go, then the game starts again.
    assert there and seen[:2] == [(119, ("gone", there)), (119, ("reset", (30, 10)))]
    assert not (game.balls or game.capsules or game.fallers)
    assert len(game.groups) <= 1 and not {b.n for b in there} & {
        b.n for b in game.solid.values()
    }
    assert game.rackets == [racket] and not racket.dead and racket.w == bricks.RACKET
    assert (racket.x, racket.y) != at and game.score == [130] and game.best == [200]
    # A new map and a ball again; the count starts again.
    whats = set()
    for _ in range(40):
        game.step(box, set())
        whats.update(e[0] for e in game.events)
    assert whats >= {"group", "serve"} and "reset" not in whats and game.solid


def test_rules() -> None:
    seen: dict[str, int] = {}
    kinds: set[str] = set()
    caught: set[str] = set()
    for seed in range(4):
        game = bricks.Game(
            random.Random(seed), rules=True, bonuses=True, multiplayer=True
        )
        for _ in range(1500):
            game.step(BOX, WALLS)
            checks(game, BOX, WALLS)
            near = game.bricks(BOX)
            kinds.update(b.kind for b in near)
            assert all(1 <= b.lives <= bricks.KINDS[b.kind][0] for b in near)
            assert {r.team for r in game.rackets} == {0, 1}
            assert len(game.rackets) <= 4  # a twin each, at most
            for what, *data in game.events:
                seen[what] = seen.get(what, 0) + 1
                if what == "catch":
                    caught.add(data[1])
                elif what == "lost":
                    assert game.score[data[1]] <= bricks.POINTS  # a capsule since
        assert len(game.score) == len(game.best) == 2
    assert kinds == set(bricks.KINDS)
    assert seen.keys() >= {"group", "break", "hit", "bump", "boom", "lost", "catch"}
    assert len(caught) >= 3 and caught <= set(bricks.BONUSES)
    assert seen["catch"] >= 12  # the rackets do go for them


def test_kinds() -> None:
    box = (0, 0, 40, 12)
    box = (0, 0, 40, 12)
    # A hard brick takes three hits.
    g = still(rules=True)
    hard = lay(g, 8, 2, "hard")
    floor = {(x, 8) for x in range(40)}  # the ball comes back
    shoot(g, 9.5, 3.0)
    lives = []
    for _ in range(60):
        g.rackets[0].dead = 2  # no racket in the way
        g.step(box, floor)
        lives.append(hard.lives)
    assert lives[0] == 2 and 1 in lives and 0 in lives and (8, 2) not in g.solid
    # A bomb takes its neighbours, bombs among them, not the far ones.
    g = still(rules=True)
    lay(g, 8, 2, "bomb")
    lay(g, 12, 2, "bomb")
    lay(g, 16, 1)
    far = lay(g, 28, 2)
    shoot(g, 9.5, 3.0)
    g.step(box, set())
    assert [e[0] for e in g.events].count("boom") == 2
    assert g.bricks(box) == [far] and g.score == [10 + 12 + 14]  # in a row
    # A bumper sends the ball away, faster, and takes two hits.
    g = still(rules=True)
    bumper = lay(g, 8, 2, "bumper")
    ball = shoot(g, 9.5, 3.0)
    g.step(box, set())
    assert bumper.lives == 1 and ball.vy > 0 and abs(ball.vx) >= 0.5 and ball.fast
    # A loose brick falls and kills the racket under it.
    g = still(rules=True)
    lay(g, 8, 2, "loose")
    g.step(box, set())
    racket = g.rackets[0]
    shoot(g, 9.5, 3.0)
    g.step(box, set())
    assert not g.bricks(box) and [(f.x, f.y) for f in g.fallers] in ([(8, 2)], [(8, 3)])
    g.balls = []
    killed = False
    for _ in range(12):
        racket.x, racket.y = 7, 7  # held there
        g.step(box, set())
        killed = killed or "kill" in {e[0] for e in g.events}
    assert killed and not g.fallers and racket.dead
    for _ in range(bricks.DEAD):
        g.step(box, set())
    assert not racket.dead  # and comes back
    # On fire, a ball goes through the bricks.
    g = still(bonuses=True)
    for y in (2, 3, 4):
        lay(g, 8, y)
    ball = shoot(g, 9.5, 5.5)
    ball.fire = 20
    for _ in range(8):
        g.rackets[0].dead = 2
        g.step(box, set())
    assert not g.bricks(box) and g.balls == [ball]


def test_bonuses() -> None:
    box = (0, 0, 40, 12)
    box = (0, 0, 40, 12)
    g = still(bonuses=True)
    g.step(box, set())
    racket = g.rackets[0]
    # A capsule sinks to the racket; small and wide change its size.
    for kind, w in (("small", bricks.SMALL), ("wide", bricks.WIDE)):
        g.capsules = [bricks.Capsule(50, racket.x + 2, racket.y - 2, kind)]
        for _ in range(8):
            g.step(box, set())
        assert not g.capsules and racket.w == w and racket.span
        mid = racket.x + racket.w // 2
        for _ in range(bricks.LAST[kind]):
            g.step(box, set())
        assert racket.w == bricks.RACKET and racket.x + racket.w // 2 == mid
    # A racket goes for a good capsule, not for a bad one.
    for kind, goes in (("fire", True), ("small", False)):
        at = (racket.x, racket.y)
        g.capsules = [bricks.Capsule(60, racket.x + 12, racket.y, kind, rest=-99)]
        g.step(box, set())
        assert ((racket.x, racket.y) != at) == goes
    g.capsules = []
    # Two balls for one, `BALLS` at most; fire and speed for all.
    ball = shoot(g, 20.5, 2.5, 0.5)
    ball.vx, ball.combo = 0.3, 2
    for n in (2, 4, bricks.BALLS, bricks.BALLS):
        g._award(bricks.Capsule(51, 0, 0, "multi"), racket, box)
        assert len(g.balls) == n
    assert len({b.vx for b in g.balls[:4]}) == 4
    assert all(abs(b.vx) <= bricks.VX and b.vy == 0.5 for b in g.balls)
    assert all((b.x, b.y, b.combo) == (20.5, 2.5, 2) for b in g.balls)
    g._award(bricks.Capsule(52, 0, 0, "fire"), racket, box)
    g._award(bricks.Capsule(53, 0, 0, "fast"), racket, box)
    assert all(b.fire == 5 * g.second and b.fast for b in g.balls)
    # A spare ball out costs nothing; the last one, the score.
    g.balls = g.balls[:2]
    for ball, y in zip(g.balls, (11.5, 2.5), strict=True):
        ball.x, ball.y, ball.vx, ball.vy = 2.5, y, 0.0, 0.5
    g.score = [40]
    g.step(box, set())
    assert [e[0] for e in g.events] == ["out"] and g.score == [40]
    g.balls[0].y, g.balls[0].fire = 11.5, 0
    g.step(box, set())
    assert [e[0] for e in g.events] == ["lost"] and g.score == [0]
    # A twin racket for a while.
    g._award(bricks.Capsule(54, 0, 0, "twin"), racket, box)
    g.step(box, set())
    assert [r.dead for r in g.rackets] == [0, 0]
    twin = g.rackets[1]
    for _ in range(bricks.LAST["twin"] // 2):
        g.balls = []
        g.step(box, set())
    g._award(bricks.Capsule(55, 0, 0, "twin"), racket, box)  # no longer for it
    assert g.rackets == [racket, twin]
    for _ in range(bricks.LAST["twin"] // 2):
        g.balls = []
        g.step(box, set())
    assert g.rackets == [racket]


def test_drops() -> None:
    """`multi` is by far the most common capsule; a game with `-b`
    has one caught within 30 s."""
    shares = bricks.BONUSES
    assert shares["multi"] >= 5 * max(
        n for kind, n in shares.items() if kind != "multi"
    )
    assert 2 * shares["multi"] > sum(shares.values())
    g = still(bonuses=True)
    box = (0, 0, 40, 12)
    box = (0, 0, 40, 12)
    kinds = []
    for i in range(400):
        one = lay(g, 3 * (i % 12), 2)
        g._smash(one, shoot(g, 1.5, 9.5), (one.x, 2))
        kinds += [c.kind for c in g.capsules]
        g.capsules = []
    assert 130 <= len(kinds) <= 190  # two bricks in five
    assert set(kinds) == set(shares) and kinds.count("multi") > len(kinds) / 2
    rows = ["", "  a few words", "", "", "more words in the way here", *[""] * 19]
    walls = walls_of(rows)
    box = (0, 0, 80, 24)
    late = 0
    for seed in range(8):
        game = bricks.Game(random.Random(seed), bonuses=True)
        caught = False
        for _ in range(30 * game.second):
            game.step(box, walls)
            checks(game, box, walls)
            caught = caught or ("catch", "multi") in {e[::2] for e in game.events}
        late += not caught
    assert late <= 3


def test_text() -> None:
    """Text stops a ball, not a racket."""
    box = (0, 0, 40, 24)
    line = {(x, 14) for x in range(4, 36)}
    g = still()
    assert (17, 14) in g._room(box, 5, set())
    g.step(box, line)
    racket = g.rackets[0]
    assert (racket.x, racket.y) == (17, 18)  # the lower half is its own
    # Over the line, a ball on its way down past the end of the line:
    # the racket goes under the line and comes out in its way.
    racket.x, racket.y = 17, 10
    ball = shoot(g, 37.5, 8.5, 0.5)
    under = hit = False
    for _ in range(30):
        g.step(box, line)
        checks(g, box, line)
        under = under or bool(line.intersection(racket.cells))
        hit = hit or any(e[0] == "bounce" for e in g.events)
    assert under and hit and g.balls == [ball] and not racket.dead
    line = {(x, 10) for x in range(4, 36)}
    # Under the text a racket is not there: the ball meets the text.
    g = still()
    g.step(box, line)
    racket = g.rackets[0]
    racket.x, racket.y = 17, 10
    ball = shoot(g, 19.5, 12.5)
    ball.owner = 7
    for _ in range(4):
        g._roll(ball, box, line)
    assert ball.vy > 0 and ball.owner == 7 and not g.events
    # With nothing to do it steps out, as near as it can, and stays.
    g.balls = []
    seen = []
    for _ in range(12):
        g.step(box, line)
        seen.append((racket.x, racket.y))
    assert seen[0] != (17, 10) and seen[1:] == [(17, 9)] * 11
    # It serves from the nearest free cell; a brick still kills it.
    racket.x, racket.y = 17, 10
    g.serve_due = 0
    for y in (9, 11):
        line |= {(x, y) for x in range(4, 36)}
    g.step(box, line)
    assert len(g.balls) == 1 and g.balls[0].at not in line
    racket.x, racket.y = 17, 10
    lay(g, 18, 10)
    g.step(box, line)
    assert racket.y != 10 and not racket.dead  # away, and back at once
    # It comes back off the text when it can.
    racket.dead = 1
    g.step(box, {(x, 18) for x in range(40)})
    assert not racket.dead and racket.y != 18
    # The only place to stop a ball is under the text: it goes there.
    floor = {(x, y) for x in range(40) for y in range(20, 24) if x != 20}
    g = still()
    g.step(box, floor)
    racket = g.rackets[0]
    ball = shoot(g, 20.5, 14.5, 0.5)
    hit = False
    for _ in range(12):
        g.step(box, floor)
        if any(e[0] == "bounce" for e in g.events):
            hit = True
            assert len(floor.intersection(racket.cells)) == 4
    assert hit and g.balls == [ball] and ball.vy < 0


def test_shots() -> None:
    """A shot is chosen for the bricks it breaks."""
    box = (0, 0, 40, 16)
    for side in (2, 32):
        # A ball on its way out, bricks on one side: sent there.
        g = still()
        g.step(box, set())
        for y in (2, 3, 4):
            lay(g, side, y)
            lay(g, side + 3, y)
        ball = shoot(g, 20.5, 6.5, 0.5)
        seen = []
        for _ in range(45):
            g.step(box, set())
            seen += [(e[0], ball.vx) for e in g.events if e[0] in ("bounce", "break")]
        assert seen[0][0] == "bounce" and (seen[0][1] < 0) == (side < 20)
        assert [what for what, _ in seen[:2]] == ["bounce", "break"]
        # The worth of a shot, between two lines: the bricks it breaks;
        # a dent is less than a brick, a bomb more.
        shut = {(x, y) for x in range(40) for y in (0, 15)}
        g = still(rules=True)
        g.step(box, shut)
        racket = g.rackets[0]
        ball = shoot(g, 20.5, 6.5, 0.5)
        flight = g._foresee(ball, box, shut)

        def worth(lx: int, g=g, racket=racket, flight=flight, shut=shut) -> float:
            i = next(i for i in flight.entries if flight.path[i + 1][2] == 11.0)
            return g._shot(racket, flight, i, (lx, 11), box, shut)

        # Hit on its left end, the ball leaves to the left.
        towards, away = (20, 16) if side < 20 else (16, 20)
        bx = 8 if side < 20 else 30
        assert worth(towards) == worth(away) == 0
        it = lay(g, bx, 3, "hard")
        dent = worth(towards)
        assert 0 < dent < 0.5 and worth(away) == 0
        g._lift(it)
        it = lay(g, bx, 3)
        one = worth(towards)
        assert 2 * dent < one <= 1 and worth(away) == 0
        g._lift(it)
        lay(g, bx, 3, "bomb")
        lay(g, bx + 3, 3)
        lay(g, bx, 2)
        assert worth(towards) == 3 * one  # a bomb: its neighbours too
    # Two teams: bricks first; a ball out by the other's side, only
    # when nothing else tells two shots apart.
    for side in (2, 32):
        g = still(multiplayer=True)
        g.step(box, set())
        low = g.rackets[1]
        ball = shoot(g, 20.5, 6.5, 0.5)
        flight = g._foresee(ball, box, set())
        i = next(i for i in flight.entries if flight.path[i + 1][2] == 11.0)
        towards, away = (20, 16) if side < 20 else (16, 20)
        out = g._shot(low, flight, i, (away, 11), box, set())
        assert 0 < out < bricks.DENT  # out by the top: the tie-break
        lay(g, 8 if side < 20 else 30, 3)
        assert g._shot(low, flight, i, (towards, 11), box, set()) > 0.5 > out
        seen = []
        for _ in range(40):
            g.step(box, set())
            seen += [e for e in g.events if e[0] in ("bounce", "break", "lost", "out")]
        assert [e[0] for e in seen[:2]] == ["bounce", "break"] and seen[0][2] is low
        assert seen[1][3] == 1  # the brick is the low team's


def test_idle() -> None:
    """A racket with no ball to stop hits one on purpose when that
    breaks more bricks; else it waits near, and does not dither."""
    box = (0, 0, 40, 16)
    lines = {(x, y) for x in range(40) for y in (1, 12)}
    for wall in (True, False):
        g = still()
        g.step(box, lines)
        racket = g.rackets[0]
        if wall:
            for y in (4, 5):
                lay(g, 3, y)
                lay(g, 6, y)
        ball = shoot(g, 30.5, 6.5, 0.5)  # up and down between two lines
        assert g._foresee(ball, box, lines).side is None
        seen, moves, turns, was = [], 0, 0, (0, 0)
        for _ in range(120):
            at = (racket.x, racket.y)
            g.step(box, lines)
            checks(g, box, lines)
            seen += [e[0] for e in g.events if e[0] in ("bounce", "break")]
            way = (racket.x - at[0], racket.y - at[1])
            if way != (0, 0):
                moves += 1
                turns += way[0] * was[0] < 0 or way[1] * was[1] < 0
                was = way
        if wall:
            assert seen[0] == "bounce" and seen.count("break") >= 3
        else:
            assert "break" not in seen and g.balls == [ball]
            assert turns <= 2 and moves <= 40 and abs(racket.x + 2 - ball.x) <= 6


def test_duel() -> None:
    """Two rackets face to face: one of them keeps away for 2 to 3 s."""
    box = (0, 0, 40, 24)

    def rally(gap: int, second: int) -> tuple[bricks.Game, list, int]:
        """A ball between two rackets `gap` rows apart, held there."""
        g = still(multiplayer=True, second=second)
        g.step(box, set())
        top, low = g.rackets
        (top.x, top.y), (low.x, low.y) = (17, 12 - gap // 2), (17, 12 + gap // 2)
        ball = shoot(g, 19.5, 11.5, 0.5)
        seen: list = []
        for _ in range(3 * second):
            g.steps += 1
            g.events = []
            g._roll(ball, box, set())
            seen += g.events
            if g.events and g.events[-1][0] == "retreat":
                break
        return g, seen, g.steps

    picked = set()
    for seed in range(6):
        g, seen, start = rally(4, 8)
        g.rng.seed(seed)
        assert [e[0] for e in seen] == ["bounce"] * 4 + ["retreat"]
        assert [e[2].team for e in seen[:4]] in ([0, 1, 0, 1], [1, 0, 1, 0])
        one = seen[-1][2]
        (other,) = [r for r in g.rackets if r is not one]
        picked.add(one.team)
        assert 2 * 8 <= one.away - start <= 3 * 8 and not other.away
        # It goes to its side of the view, off the other, and stays;
        # there it still stops a ball on its way out.
        while g.steps < one.away:
            g.step(box, set())
            checks(g, box, set())
            assert "retreat" not in {e[0] for e in g.events}
            if g.steps > start + 4:
                rows = abs(one.y - other.y)
                assert rows > bricks.NEAR or one.y in (2, 21)
                assert (one.y < 12) == (one.team == 0)
        assert abs(one.y - other.y) > bricks.NEAR
        # Then it plays again.
        at, moved = (one.x, one.y), False
        for _ in range(60):
            g.step(box, set())
            moved = moved or (one.x, one.y) != at
        assert moved
    # Far from each other, or one team: no duel.
    assert "retreat" not in {e[0] for e in rally(8, 16)[1]}
    assert [e[0] for e in rally(8, 16)[1]].count("bounce") >= 4
    # Two balls, each hit by one team: no duel either.
    g = still(multiplayer=True)
    for i in range(8):
        g._duel(g.rackets[i % 2], bricks.Ball(i % 2, 1.5, 1.5, 0.0, 0.5))
    assert not g.events
    for i in range(4):
        g._duel(g.rackets[i % 2], bricks.Ball(5, 1.5, 1.5, 0.0, 0.5))
    assert [e[0] for e in g.events] == ["retreat"]
    g = still()
    for _ in range(6):
        g._duel(g.rackets[0], bricks.Ball(9, 1.5, 1.5, 0.0, 0.5))
    assert not g.events and not g.rackets[0].away


def test_player() -> None:
    """The racket of a player goes where the arrows say, as the others
    do: stopped by bricks and the sides, not by text; no one steers it."""
    box = (0, 0, 40, 16)
    line = {(x, 10) for x in range(40)}
    g = still(player=0)
    g.step(box, line)
    racket = g.rackets[0]
    assert g.mine is racket and (racket.x, racket.y) == (17, 12)
    # A ball on its way out: it is not sent after it.
    ball = shoot(g, 30.5, 11.5, 0.5)
    ball.vx = -0.3
    lost = False
    for _ in range(12):
        g.step(box, line)
        lost = lost or "lost" in {e[0] for e in g.events}
        g.serve_due = 10**9
    assert (racket.x, racket.y) == (17, 12) and lost and not g.balls
    g.serve_due = 10**9
    # A press: `HELD` steps, `REACH_X` cells a step; then it stops.
    g.press("right")
    seen = []
    for _ in range(4):
        g.step(box, line)
        seen.append(racket.x)
    assert seen == [20, 23, 23, 23] and bricks.REACH_X >= bricks.MOVES
    # Held down, it goes on, to the side of the view.
    for _ in range(8):
        g.press("right")
        g.step(box, line)
    assert racket.x == 35
    # The opposite arrow stops it; a key that is no arrow does nothing.
    racket.x = 20
    g.press("right")
    g.step(box, line)
    g.press("left")
    g.press("a")
    g.step(box, line)
    g.step(box, line)
    assert racket.x == 23
    racket.x = 35
    # Up, a row a step, under the text and out; both ways at once.
    rows = []
    for _ in range(4):
        g.press("up")
        g.press("left")
        g.step(box, line)
        checks(g, box, line)
        rows.append((racket.x, racket.y))
    assert rows == [(32, 11), (29, 10), (26, 9), (23, 8)]
    for _ in range(3):
        g.step(box, line)
    assert (racket.x, racket.y) == (20, 7)  # what was held is done
    # A brick stops it.
    lay(g, 20, 5)
    lay(g, 10, 6)
    for key, at in (("up", (20, 6)), ("left", (13, 6))):
        for _ in range(6):
            g.press(key)
            g.step(box, line)
            checks(g, box, line)
        assert (racket.x, racket.y) == at
    # Killed, it comes back.
    g._kill(racket)
    for _ in range(bricks.DEAD):
        g.step(box, line)
    assert not racket.dead and g.mine is racket
    # With a player a ball goes half as fast, the foresight too.
    ways = []
    for player in (None, 0):
        g = still(player=player)
        g.step(box, set())
        g.rackets[0].dead = 10**6
        ball = shoot(g, 5.5, 13.5)
        ball.vx = 0.5
        told = g._foresee(ball, box, set()).path
        for _ in range(8):
            g.step(box, set())
        ways.append((ball.x - 5.5, 13.5 - ball.y))
        k = max(i for i, p in enumerate(told) if p[0] <= 8)
        assert told[k][1:3] == (ball.x, ball.y)
    assert ways == [(6.0, 6.0), (3.0, 3.0)]
    # Two teams: the player has the bottom one; the top one plays alone,
    # and so does a twin of the player.
    g = still(multiplayer=True, bonuses=True, player=1)
    g.step(box, set())
    top, low = g.rackets
    assert g.mine is low and (low.team, top.team) == (1, 0)
    at = (low.x, low.y)
    ball = shoot(g, 30.5, 9.5)
    ball.vx = -0.3
    hits = []
    for _ in range(40):
        g.step(box, set())
        hits += [e[2] for e in g.events if e[0] == "bounce"]
    assert hits and hits[0] is top and (low.x, low.y) == at and low not in hits
    g._award(bricks.Capsule(54, 0, 0, "twin"), low, box)
    twin = g.rackets[-1]
    assert twin.team == 1 and g.mine is low
    ball = shoot(g, 30.5, 4.5, 0.5)
    ball.vx = -0.3
    hits = []
    for _ in range(30):
        g.step(box, set())
        hits += [e[2] for e in g.events if e[0] == "bounce"]
    assert twin in hits and (low.x, low.y) == at
    g.press("down")
    g.step(box, set())
    assert (low.x, low.y) == (at[0], at[1] + 1)
    # The others take the pace of the player: the mean of its moves over
    # `PACED` seconds, within `PACES`. A player alone, no player: `MOVES`.
    wide = (0, 0, 80, 24)
    for kw in ({}, {"player": 0}, {"multiplayer": True}):
        g = still(**kw)
        for _ in range(2 * bricks.PACED * g.second):
            g.press("right")
            g.step(wide, set())
        assert g.pace == bricks.MOVES and g.reach == bricks.MOVES
    g = still(multiplayer=True, player=1)
    g.step(wide, set())
    top, low = g.rackets
    assert g.pace == bricks.MOVES
    shoot(g, 70.5, 12.5).vx = 0.0
    for _ in range(bricks.PACED * g.second):  # still: the slowest
        was = (top.x, top.y)
        g.step(wide, set())
        assert abs(top.x - was[0]) + abs(top.y - was[1]) <= bricks.MOVES
    assert g.pace == bricks.PACES[0]
    far = 0
    for i in range(40):
        was = (top.x, top.y)
        shoot(g, 5.5 if i < 20 else 70.5, 12.5).vx = 0.0
        g.step(wide, set())
        far += (moved := abs(top.x - was[0]) + abs(top.y - was[1]))
        assert moved <= 1
    assert 10 <= far <= 20  # half a cell a step
    key = "left"
    for i in range(bricks.PACED * g.second):  # to and fro, all the time
        if i % 8 == 0:
            g.press(key)  # stops it
            key = "left" if key == "right" else "right"
        g.press(key)
        g.step(wide, set())
    assert g.pace > bricks.MOVES and g.pace <= bricks.PACES[1]
    # Face to face: the one that keeps away is never the player's.
    for seed in range(8):
        g = still(multiplayer=True, player=1)
        g.rng.seed(seed)
        for i in range(4):
            g._duel(g.rackets[i % 2], bricks.Ball(5, 1.5, 1.5, 0.0, 0.5))
        assert [e[2] for e in g.events] == [g.rackets[0]] and not g.rackets[1].away


def test_racket() -> None:
    box = (0, 0, 40, 16)
    g = still()
    g.step(box, set())
    racket = g.rackets[0]
    assert (racket.x, racket.y, racket.w, racket.dead) == (17, 12, 5, 0)
    # One team: the top of the view sends the ball back, the racket
    # keeps the bottom, under the ball.
    ball = shoot(g, 30.5, 10.5)
    ball.vx = -0.3
    top = hits = 0
    for _ in range(160):
        vy = ball.vy
        g.step(box, set())
        if any(e[0] == "bounce" for e in g.events):
            assert racket.y > ball.at[1] and ball.vy < 0
            hits += 1
        elif ball.vy != vy:
            assert ball.at[1] == 0 and ball.vy > 0
            top += 1
    assert top >= 3 and hits >= 3 and g.balls == [ball]
    assert g._foresee(bricks.Ball(5, 9.5, 3.5, 0.2, -0.5), box, set()).side == 1
    # With two, it is open: a ball goes out by the top.
    g = still(multiplayer=True)
    assert g._foresee(bricks.Ball(5, 9.5, 3.5, 0.2, -0.5), box, set()).side == -1
    # A ball is served up; alone a racket waits under the ball.
    g = still()
    g.step(box, set())
    g.serve_due = 0
    g.step(box, set())
    assert g.balls[0].vy < 0 and g.balls[0].at[1] < g.rackets[0].y
    # Two rackets: each keeps its side, and loses its score there.
    g = still(multiplayer=True)
    g.step(box, set())
    top, low = g.rackets
    assert top.y < low.y and (top.team, low.team) == (0, 1)
    g.score = [50, 70]
    g.step(box, set())
    g.balls = [bricks.Ball(9, 3.5, 15.5, 0.0, 0.5)]
    g.step(box, set())
    assert g.score == [50, 0] and g.events[-1] == ("lost", (3, 15), 1)
    g.balls = [bricks.Ball(10, 36.5, 0.25, 0.0, -0.5)]
    g.step(box, set())
    assert g.score == [0, 0] and g.best == [50, 70] and not g.balls


def test_art() -> None:
    for kind, (lives, _) in bricks.KINDS.items():
        for left in range(1, lives + 1):
            look = _bricks.brick(kind, left, 3)
            for frame in look.get("frames") or [look]:
                text = "".join(run["t"] for run in frame["cells"][0])
                assert len(text) == bricks.BW
                assert text[0] + text[-1] in ("⟦⟧", "⟨⟩")
    for w in (bricks.SMALL, bricks.RACKET, bricks.WIDE):
        text = _bricks.racket(w)[0][0]["t"]
        assert len(text) == w and text[0] + text[-1] == "()"
    assert _bricks.racket(5)[0][0]["t"] == "(━━━)"
    assert _bricks.racket(5, 1)[0][0]["fg"] == _bricks.TEAM[1]
    assert set(_bricks.LABEL) == set(bricks.BONUSES)
    assert "".join(r["t"] for r in _bricks.board([120])[0]) == "◆ 120"
    row = _bricks.board([5, 70], [90, 70])[0]
    assert "".join(r["t"] for r in row) == "▲ 5  ▼ 70  best 90 70"


def test_bricks(session: Pilot) -> None:
    assert "bricks" in APPS
    page(session)
    args = ["-s", session.session, "--seed", "4", "--speed", "40"]
    seen: set[str] = set()

    def look(host: str) -> bool:
        seen.update(host)
        return all(it in host for it in ("(━━━)", "⟦=⟧", "◆")) and bool(seen & {*"▀▄"})

    watch(session, lambda: bricks.main(args, seconds=1.5), look)


def test_bricks_grab(session: Pilot) -> None:
    """`--grab`: the arrows are taken while it runs, given back after.
    No key of a host keyboard can be typed here."""
    page(session)
    args = ["-s", session.session, "--seed", "4", "--speed", "40", "--grab"]
    grabbed = []

    def look(host: str) -> bool:
        grabbed.append(session.info()["grabbed"])
        return "←↑↓→  ctrl+t  ◆" in host and "(━━━)" in host

    watch(session, lambda: bricks.main(args, seconds=1.5), look)
    assert any(grabbed) and not session.info()["grabbed"]


def test_bricks_all(session: Pilot) -> None:
    page(session)
    args = ["-s", session.session, "--seed", "4", "--speed", "60", "-a"]
    seen: set[str] = set()

    def look(host: str) -> bool:
        seen.update(host)
        # One racket, its score and the best, a ball, bricks of several kinds.
        return (
            host.count("(━━━)") == 1
            and all(it in host for it in ("◆", "best", "⟦=⟧"))
            and not {*"▲▼"} & {*host}
            and bool(seen & {*"▀▄"})
            and len(seen & {*"≡⟨oO*"}) >= 3
        )

    watch(session, lambda: bricks.main(args, seconds=4), look)


def test_bricks_all_two(session: Pilot) -> None:
    page(session)
    args = ["-s", session.session, "--seed", "4", "--speed", "60", "-a", "-m"]
    seen: set[str] = set()

    def look(host: str) -> bool:
        seen.update(host)
        # Two rackets and their scores, a ball, bricks of several kinds.
        return (
            host.count("(━━━)") >= 2
            and all(it in host for it in ("▲", "▼", "⟦=⟧"))
            and bool(seen & {*"▀▄"})
            and len(seen & {*"≡⟨oO*"}) >= 3
        )

    watch(session, lambda: bricks.main(args, seconds=4), look)


def test_crowd() -> None:
    """No `multi` is dropped with `CROWD` balls or more in play."""
    for n, some in ((bricks.CROWD - 1, True), (bricks.CROWD, False)):
        game = bricks.Game(random.Random(3), bonuses=True)
        game.balls = [bricks.Ball(100 + i, 5.5, 5.5, 0.3, 0.5) for i in range(n)]
        for i in range(300):
            brick = bricks.Brick(200 + i, 0, 0)
            game._lay(brick)
            game._smash(brick, game.balls[0], (0, 0))
        kinds = {cap.kind for cap in game.capsules}
        assert ("multi" in kinds) is some and kinds - {"multi"}
