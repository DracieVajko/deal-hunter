from pathlib import Path

from src.utils.fileio import write_text_atomic


def test_write_text_atomic_replaces_content(tmp_path):
    path = tmp_path / "state" / "file.json"
    write_text_atomic(path, "first")
    write_text_atomic(path, "second")
    assert path.read_text(encoding="utf-8") == "second"
    assert list(path.parent.glob("*.tmp")) == []


def test_write_text_atomic_keeps_old_file_on_failure(tmp_path, monkeypatch):
    path = tmp_path / "file.txt"
    write_text_atomic(path, "keep")
    monkeypatch.setattr("src.utils.fileio.os.replace", lambda *a: (_ for _ in ()).throw(OSError("boom")))
    try:
        write_text_atomic(path, "new")
    except OSError:
        pass
    assert path.read_text(encoding="utf-8") == "keep"
