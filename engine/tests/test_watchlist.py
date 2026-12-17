"""Watchlist persistence and CLI argument tests."""

from typer.testing import CliRunner

from src.cli import app
from src.config.models import AppConfig, StorageConfig
import importlib

from src.history.watchlist import WatchlistManager

app_module = importlib.import_module("src.cli.app")
runner = CliRunner()


def test_add_item_update_persists(tmp_path):
    path = tmp_path / "watchlist.json"
    manager = WatchlistManager(path=path)
    manager.add_item("https://x/1", "Item", 100.0)
    manager.add_item("https://x/1", "Item", 80.0)

    reloaded = WatchlistManager(path=path)
    assert reloaded.get_item("https://x/1").target_price_eur == 80.0


def test_cli_add_passes_threshold_as_threshold(tmp_path, monkeypatch):
    storage_file = tmp_path / "watchlist.json"
    config = AppConfig(storage=StorageConfig(db_path=str(tmp_path / "deals.db")))
    monkeypatch.setattr(WatchlistManager, "STORAGE_FILE", str(storage_file))
    monkeypatch.setattr(app_module, "load_config", lambda *a, **k: config)

    result = runner.invoke(
        app,
        [
            "history", "watchlist", "add",
            "--url", "https://x/1",
            "--title", "Item",
            "--target-price", "100",
            "--threshold", "7",
        ],
    )
    assert result.exit_code == 0, result.output
    assert "Added to watchlist: Item" in result.output

    saved = WatchlistManager(path=storage_file).get_item("https://x/1")
    assert saved is not None
    assert saved.alert_threshold_pct == 7.0
    assert saved.target_price_eur == 100.0
