"""Package entry: python -m src.cli.

The console encoding is pinned to UTF-8 first. Command help and reports carry
Slovak/Czech/German text, and a cp1252 Windows console raises
UnicodeEncodeError mid-render instead of printing.
"""

import contextlib
import sys

for _stream in (sys.stdout, sys.stderr):
    _reconfigure = getattr(_stream, "reconfigure", None)
    if callable(_reconfigure):
        with contextlib.suppress(Exception):
            _reconfigure(encoding="utf-8", errors="replace")

from src.cli.app import app as cli_app  # noqa: E402 - after the stream fix

if __name__ == "__main__":
    cli_app()
