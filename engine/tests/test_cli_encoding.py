"""The CLI must render help on a non-UTF-8 console.

The help text and reports contain Slovak/Czech/German characters. On Windows a
cp1252 console raised UnicodeEncodeError while rich was writing the help, so
`python -m src.cli --help` exited through a traceback.
"""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def test_cli_help_survives_a_cp1252_console():
    env = dict(os.environ, PYTHONIOENCODING="cp1252")
    run = subprocess.run(
        [sys.executable, "-m", "src.cli", "--help"],
        cwd=ROOT,
        env=env,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=180,
    )
    assert run.returncode == 0, run.stderr[-2000:]
    assert "Usage" in run.stdout
