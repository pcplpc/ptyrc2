# SPDX-License-Identifier: GPL-3.0-or-later
"""`ptyrc app <name> [options]`: run a client app.

`ptyrc-app --catalog`: the apps and their options, as JSON.
`ptyrc-app --declares <name> [options]`: what it asks, as JSON.
"""

from __future__ import annotations

import importlib
import json
import os
import shutil
import sys
from collections.abc import Sequence

from . import APPS

__all__ = ["main"]


def usage() -> str:
    width = max(map(len, APPS))
    lines = ["usage: ptyrc app <name> [options]", "", "apps:"]
    lines += [f"  {name:{width}}  {doc}" for name, doc in APPS.items()]
    lines += ["", "`ptyrc app <name> --help`: the options of an app."]
    return "\n".join(lines)


def main(argv: Sequence[str] | None = None) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    if not argv or argv[0] in ("-h", "--help"):
        print(usage())
        return 0 if argv else 2
    name, rest = argv[0], argv[1:]
    if name == "--catalog":
        from . import _catalog

        print(_catalog.dump())
        return 0
    if name == "--declares":
        from . import _catalog

        app = rest[0] if rest else ""
        print(json.dumps(_catalog.declares(app, rest[1:]), ensure_ascii=False))
        return 0
    if name not in APPS:
        print(f"ptyrc app: no app named {name}\n\n{usage()}", file=sys.stderr)
        return 2
    if "-h" in rest or "--help" in rest:
        # The help of an app: 80 columns at most, whatever the terminal.
        columns = shutil.get_terminal_size().columns
        os.environ["COLUMNS"] = str(min(columns, 80))
    return importlib.import_module(f"ptyrc_apps.{name}").main(rest)


if __name__ == "__main__":
    raise SystemExit(main())
