import pathlib
import subprocess
import sys


def test_config_does_not_import_searcher():
    src = (pathlib.Path(__file__).resolve().parents[1] / "src/config/__init__.py").read_text(encoding="utf-8")
    assert "src.searcher" not in src and "searcher.currency" not in src


def test_llm_client_does_not_import_deal():
    src = (pathlib.Path(__file__).resolve().parents[1] / "src/llm/client.py").read_text(encoding="utf-8")
    assert "from src.searcher.adapters.base import Deal" not in src
    assert "import Deal" not in src


def test_core_packages_do_not_import_playwright():
    code = (
        "import sys\n"
        "import src.storage, src.output, src.history\n"
        "loaded = sorted(m for m in sys.modules if m.startswith('playwright'))\n"
        "assert not loaded, loaded\n"
    )
    result = subprocess.run(  # noqa: S603 - fixed interpreter and literal code
        [sys.executable, "-c", code],
        cwd=pathlib.Path(__file__).resolve().parents[1],
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 0, result.stderr
