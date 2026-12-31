import pytest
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


@pytest.mark.asyncio
async def test_check_prices_uses_the_searcher_and_records_the_sighting(tmp_path):
    from src.domain.deal import Deal

    class FakeSearcher:
        def __init__(self):
            self.calls = []

        async def search(self, prompt, condition="any", category="any", **kwargs):
            self.calls.append((prompt, condition, category))
            return [Deal(url="https://x/1", title="Item", price_eur=80.0, condition="used", site_name="bazos")]

    manager = WatchlistManager(path=tmp_path / "watchlist.json")
    manager.add_item("https://x/1", "Item", target_price_eur=100.0, condition="used")
    searcher = FakeSearcher()
    checked = await manager.check_prices(searcher, None)
    assert searcher.calls == [("Item", "used", "any")]
    assert len(checked) == 1 and checked[0]["price_eur"] == 80.0
    assert checked[0]["target_reached"] is True
    assert WatchlistManager(path=tmp_path / "watchlist.json").get_item("https://x/1").last_price_eur == 80.0


@pytest.mark.asyncio
async def test_check_prices_dispatches_notifications(tmp_path):
    from src.domain.deal import Deal
    from src.notifications.base import Alert

    class FakeSearcher:
        async def search(self, prompt, condition="any", category="any", **kwargs):
            return [Deal(url="https://x/2", title="Item", price_eur=75.0, condition="used", site_name="bazos")]

    class FakeNotifications:
        channels = []
        def __init__(self):
            self.sent = []

        async def send_alert(self, alert: Alert, channels=None):
            self.sent.append(alert)
            return True

    manager = WatchlistManager(path=tmp_path / "watchlist.json")
    manager.add_item("https://x/2", "Item", target_price_eur=100.0)
    nm = FakeNotifications()
    manager.notifications = nm
    checked = await manager.check_prices(FakeSearcher(), None)
    assert len(checked) == 1
    assert len(nm.sent) == 1
    assert "Target price reached" in nm.sent[0].title
