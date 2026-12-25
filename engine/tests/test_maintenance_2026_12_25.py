"""Regression tests for the faults fixed in the 2026-12-25 maintenance pass."""

from __future__ import annotations

import asyncio
import importlib.util
import json
import subprocess
from datetime import datetime, timedelta
from pathlib import Path
from types import SimpleNamespace

import pytest
from typer.testing import CliRunner

from src.config.models import LocalCoordinationConfig
from src.notifications.base import Alert, NotificationChannel
from src.notifications.manager import NotificationManager
from src.storage.manager import StorageManager

ENGINE = Path(__file__).resolve().parents[1]


# --- alerts ---------------------------------------------------------------
class _Channel(NotificationChannel):
    def __init__(self, name, ok, echo=False):
        super().__init__(name)
        self.ok, self.local_echo, self.sent = ok, echo, 0

    async def send(self, alert):
        self.sent += 1
        if isinstance(self.ok, Exception):
            raise self.ok
        return self.ok


def _manager(*channels):
    manager = NotificationManager()
    for channel in channels:
        manager.add_channel(channel)
    return manager


@pytest.mark.parametrize(
    ("channels", "expected"),
    [
        ([("mail", True, False)], True),
        ([("mail", False, False)], False),
        ([("mail", RuntimeError("down"), False)], False),
        ([("mail", False, False), ("hook", True, False)], True),
        ([("console", True, True)], True),
        # The console always prints; that must not hide the failed real channel.
        ([("console", True, True), ("mail", False, False)], False),
        ([], False),
    ],
)
def test_send_alert_reports_whether_the_user_was_reached(channels, expected):
    manager = _manager(*(_Channel(*spec) for spec in channels))
    assert asyncio.run(manager.send_alert(Alert("t", "m"))) is expected


def test_failed_alert_stays_due_and_is_sent_on_the_next_run(tmp_path):
    from src.domain.deal import Deal
    from src.intelligence.price_tracker import AlertRuleEngine

    storage = StorageManager(str(tmp_path / "a.db"))
    try:
        storage.create_run("r", "p", "any", "any")
        url = "https://bazos.sk/i/1"
        storage.save_price_alert_rule(url, "Dron", target_price_eur=150.0, condition="used")
        storage.save_deal(
            Deal(url=url, title="Dron", price_eur=100.0, condition="used",
                 category="electronics", site_name="bazos"), "r")
        channel = _Channel("mail", False)
        engine = AlertRuleEngine(storage, _manager(channel))

        asyncio.run(engine.evaluate_rules())
        assert storage.list_price_alert_rules()[0]["last_triggered"] is None

        channel.ok = True
        asyncio.run(engine.evaluate_rules())
        assert channel.sent == 2
        assert storage.list_price_alert_rules()[0]["last_triggered"] is not None
        asyncio.run(engine.evaluate_rules())
        assert channel.sent == 2
    finally:
        storage.db.close()


# --- condition ------------------------------------------------------------
@pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("Obnovené iPhone 13", "refurbished"),
        ("iPhone 13 erneuert", "refurbished"),
        ("Renewed laptop, like new", "refurbished"),
        ("Generalüberholt", "refurbished"),
        ("Factory unopened", "new"),
        ("Unused, in box", "new"),
        ("Nepoužitý kábel", "new"),
        ("Nerozbalený mobil", "new"),
        ("Rozbalené, plná záruka", "open_box"),
        ("Ako nový, bez škrabancov", "used"),
        ("Wie neu", "used"),
        ("Použité auto", "used"),
        ("Nová batéria", "new"),
        ("Brand New", "new"),
        ("Neuer Akku", "new"),
        ("News reader stand", "unknown"),
        ("Focused beam lamp", "unknown"),
        ("Lampa 12V", "unknown"),
        ("", "unknown"),
        (None, "unknown"),
    ],
)
def test_condition_reads_whole_words(text, expected):
    from src.searcher.condition import detect_condition

    assert detect_condition(text) == expected


def test_adapters_share_detection_but_keep_their_own_default():
    from src.searcher.adapters import AmazonAdapter, EbayAdapter, ProfileAdapter

    adapters = {AmazonAdapter: "new", EbayAdapter: "used", ProfileAdapter: "unknown"}
    for adapter, default in adapters.items():
        assert adapter._detect_condition("Lampa 12V") == default
        assert adapter._detect_condition("Renewed") == "refurbished"
    # Amazon prints this under new items.
    assert AmazonAdapter._detect_condition("Cable 9 EUR (3 used & new offers)") == "new"


# --- watched product price ------------------------------------------------
class _Element:
    def __init__(self, text):
        self.text = text

    async def inner_text(self):
        return self.text

    async def get_attribute(self, _name):
        return self.text


class _ProductPage:
    def __init__(self, elements, body=""):
        self.elements, self.body = elements, body

    async def goto(self, *_a, **_k):
        return None

    async def wait_for_timeout(self, _ms):
        return None

    async def query_selector(self, selector):
        text = self.elements.get(selector)
        return _Element(text) if text is not None else None

    async def inner_text(self, _selector):
        return self.body

    async def title(self):
        return "Product"


@pytest.mark.parametrize(
    ("elements", "body", "expected"),
    [
        ({".price": "1.299,00 €"}, "", 1299.0),
        ({".price": "1.299 €"}, "", 1299.0),
        ({".price": "1 299,90 €"}, "", 1299.9),
        ({".price": "19,99 €"}, "", 19.99),
        ({"meta[property='product:price:amount']": "1299.00"}, "", 1299.0),
        ({}, "Cena: 1.299,00 €", 1299.0),
        ({}, "nothing here", None),
    ],
)
def test_watched_product_price_formats(elements, body, expected):
    from src.cli.commands.watch import _fetch_product

    info = asyncio.run(_fetch_product(_ProductPage(elements, body), "https://x.sk/p"))
    assert info["price"] == expected


def test_watched_product_price_is_converted_from_crowns():
    from src.cli.commands.watch import _fetch_product
    from src.searcher.currency import to_eur

    amount = "meta[property='product:price:amount']"
    currency = "meta[property='product:price:currency']"
    for elements in ({".price": "32 990 Kč"}, {amount: "32990", currency: "CZK"}):
        info = asyncio.run(_fetch_product(_ProductPage(elements), "https://x.cz/p"))
        assert info["price"] == pytest.approx(to_eur(32990, "CZK"), abs=0.01)


# --- scheduler ------------------------------------------------------------
class _Searcher:
    def __init__(self, calls, fail=False):
        self.calls, self.fail = calls, fail

    async def __aenter__(self):
        return self

    async def __aexit__(self, *_a):
        return False

    async def search(self, prompt, *_a):
        self.calls.append(prompt)
        if self.fail:
            raise RuntimeError("site down")
        return []


def _service(tmp_path, storage, policies=None, fail=False):
    from src.scheduler.service import SchedulerService

    calls: list[str] = []

    def make(policy=None):
        if policies is not None:
            policies.append(policy)
        return _Searcher(calls, fail)

    service = SchedulerService(
        storage, make, poll_interval=0.01,
        single_dir=tmp_path / "single", watchdog_dir=tmp_path / "watchdog")
    return service, calls


def _prompt(tmp_path, folder, body):
    path = tmp_path / folder / "job.txt"
    path.parent.mkdir(exist_ok=True)
    path.write_text(body, encoding="utf-8")
    return path


async def _run_queued(service):
    while service.queue.waitlist_size:
        job = await service.queue.next_job()
        await service._run_job(job)
        service._in_flight.discard(job.id)
        await service.queue.done()


@pytest.fixture
def storage(tmp_path):
    store = StorageManager(str(tmp_path / "s.db"))
    yield store
    store.db.close()


@pytest.mark.parametrize("fail", [False, True])
def test_watchdog_runs_again_the_next_day_in_a_running_service(
    tmp_path, storage, monkeypatch, fail
):
    from src.scheduler import file_jobs, service as service_module

    class Clock(datetime):
        offset = timedelta(0)

        @classmethod
        def now(cls, tz=None):
            return datetime.now(tz) + cls.offset

    monkeypatch.setattr(file_jobs, "datetime", Clock)
    monkeypatch.setattr(service_module, "datetime", Clock)
    _prompt(tmp_path, "watchdog", "EV do 10 000 eur")
    service, calls = _service(tmp_path, storage, fail=fail)

    async def scenario():
        for _poll in range(3):
            await service._enqueue_file_jobs()
            await _run_queued(service)
        assert len(calls) == 1  # one attempt per day, also after a failure
        Clock.offset = timedelta(days=1)
        await service._enqueue_file_jobs()
        await _run_queued(service)
        assert len(calls) == 2

    asyncio.run(scenario())


def test_file_priority_reaches_the_searcher(tmp_path, storage):
    _prompt(tmp_path, "single", "priority: priority\n---\nMini PC")
    policies: list = []
    service, _ = _service(tmp_path, storage, policies)

    async def scenario():
        await service._enqueue_file_jobs()
        await _run_queued(service)

    asyncio.run(scenario())
    assert policies == ["force"]


def test_schedule_time_is_honoured_by_the_daemon_but_not_the_daily_batch(tmp_path, storage):
    from src.scheduler import file_jobs

    path = _prompt(tmp_path, "watchdog", "schedule: 18:00\n---\nEV")
    job = file_jobs.parse_prompt_file(path, "watchdog")
    assert not file_jobs.is_due(job, datetime(2026, 1, 1, 17, 59))
    assert file_jobs.is_due(job, datetime(2026, 1, 1, 18, 0))

    path.write_text("schedule: evening\n---\nEV", encoding="utf-8")
    assert file_jobs.is_due(file_jobs.parse_prompt_file(path, "watchdog"))

    path.write_text("schedule: 23:59\n---\nEV", encoding="utf-8")
    service, _ = _service(tmp_path, storage)

    async def scenario():
        await service._enqueue_file_jobs(honour_schedule=True)
        waiting = service.queue.waitlist_size
        await service._enqueue_file_jobs()
        return waiting, service.queue.waitlist_size

    if datetime.now().strftime("%H:%M") < "23:58":
        assert asyncio.run(scenario()) == (0, 1)


# --- browser --------------------------------------------------------------
class _Dying:
    def __init__(self, log, name):
        self.log, self.name = log, name

    async def close(self):
        self.log.append(self.name)
        raise RuntimeError("Target closed")

    stop = close


@pytest.mark.parametrize(
    ("cdp", "expected"),
    [(False, ["context", "browser", "playwright"]), (True, ["browser", "playwright"])],
)
def test_closing_a_crashed_browser_does_not_raise(cdp, expected):
    from src.browser.manager import BrowserManager

    manager = BrowserManager.__new__(BrowserManager)
    log: list[str] = []
    manager._cdp_connected = cdp
    manager._context = _Dying(log, "context")
    manager._browser = _Dying(log, "browser")
    manager._playwright = _Dying(log, "playwright")
    asyncio.run(manager.close())
    assert log == expected
    assert manager._browser is None and manager._playwright is None


# --- local model slots ----------------------------------------------------
@pytest.mark.parametrize("models", [("a", "a"), ("a", "b")])
def test_parallel_agents_never_exceed_the_model_limit(models):
    from src.llm.model_monitor import LocalModelMonitor

    cfg = LocalCoordinationConfig(
        enabled=True, policy="wait", max_concurrent_models=1,
        wait_timeout_seconds=0, wait_poll_seconds=1)
    monitor = LocalModelMonitor(cfg)
    resident: list[str] = []
    monitor._count_loaded = lambda: len(resident)
    monitor._is_our_model_loaded = lambda key, backend: key in resident

    async def load(key, backend):
        await asyncio.sleep(0.02)
        resident.append(key)
        return True

    monitor._load = load

    async def scenario():
        return await asyncio.gather(*(monitor.acquire(m) for m in models))

    results = asyncio.run(scenario())
    assert len(resident) == 1
    assert [ok for ok, _ in results] == ([True, True] if models[0] == models[1] else [True, False])
    asyncio.run(scenario())  # a second event loop must not trip over the lock


# --- login sessions -------------------------------------------------------
def _login_script():
    spec = importlib.util.spec_from_file_location("ads_login_script", ENGINE / "scripts" / "login.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_sessions_folder_follows_the_environment_after_import(tmp_path, monkeypatch):
    from src.searcher import sessions

    monkeypatch.setenv("DEAL_HUNTER_SESSIONS", str(tmp_path / "late"))
    saved = sessions.save_cookies("ebay", [{"name": "c"}])
    assert saved.parent == tmp_path / "late"
    assert [p.name for p in saved.parent.iterdir()] == ["ebay.json"]
    assert sessions.load_cookies("ebay") == [{"name": "c"}]
    # The manual login script and the searches must use the same file.
    assert _login_script().session_file("ebay") == saved


# --- diagnostics ----------------------------------------------------------
def test_diagnostics_test_the_configured_shop_address():
    from src.searcher.adapters.factory import build_adapter

    adapter = build_adapter(SimpleNamespace(
        name="alza_cz", adapter_class="alza", base_url="https://www.alza.cz", currency="CZK"))
    assert (adapter.base_url, adapter.currency) == ("https://www.alza.cz", "CZK")


def test_diagnostics_support_profile_only_shops(monkeypatch):
    from src.searcher.adapters import ProfileAdapter, factory

    ready = [p for p in factory.load_profiles().values() if p.is_runtime_ready]
    assert ready
    profile = ready[0]
    site = SimpleNamespace(
        name=profile.site_id, adapter_class="profile", base_url=profile.base_url, currency="")
    assert isinstance(factory.build_adapter(site), ProfileAdapter)
    monkeypatch.setattr(factory, "load_profiles", dict)
    with pytest.raises(ValueError):
        factory.build_adapter(site)


# --- updater --------------------------------------------------------------
def test_local_work_ahead_of_github_is_not_an_update(tmp_path):
    from src.updater import check_for_updates

    def git(cwd, *args):
        subprocess.run(
            ["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid",
             "-c", "commit.gpgsign=false", *args],
            cwd=cwd, check=True, capture_output=True)

    remote, local, other = tmp_path / "r.git", tmp_path / "local", tmp_path / "other"
    git(tmp_path, "init", "--bare", "-b", "master", str(remote))
    git(tmp_path, "init", "-b", "master", str(local))
    git(local, "remote", "add", "origin", str(remote))
    git(local, "commit", "--allow-empty", "-m", "one")
    git(local, "push", "origin", "master")
    git(local, "commit", "--allow-empty", "-m", "local only")
    assert check_for_updates(local, "master").update_available is False

    git(tmp_path, "clone", str(remote), str(other))
    git(other, "commit", "--allow-empty", "-m", "newer")
    git(other, "push", "origin", "master")
    assert check_for_updates(local, "master").update_available is True


# --- reports and options --------------------------------------------------
def test_significant_change_respects_the_threshold():
    from src.intelligence.change_detector import RunChangeReport

    report = RunChangeReport("b", "a", "p", "now", price_changes=[{"change_pct": -4.0}])
    assert not report.has_significant_changes(10.0)
    assert report.has_significant_changes(3.0)


def test_trends_json_is_json(tmp_path, monkeypatch):
    from src.cli.commands import history

    config = SimpleNamespace(storage=SimpleNamespace(db_path=str(tmp_path / "t.db")))
    monkeypatch.setattr(history, "load_config", lambda: config)
    result = CliRunner().invoke(history.history_app, ["trends", "--format", "json"])
    assert result.exit_code == 0, result.output
    assert isinstance(json.loads(result.output), dict)


def test_diamond_search_applies_winners(monkeypatch):
    from src.cli.commands import search

    config = SimpleNamespace(search=SimpleNamespace(
        diamond_search=SimpleNamespace(enabled=True), winners_count=3,
        max_sites=None, user_country="SK"))
    monkeypatch.setattr(search, "_load_config", lambda: config)
    monkeypatch.setattr(search, "LLMClient", lambda *_a, **_k: None)

    async def stop(*_a, **_k):
        raise ValueError("stop here")

    monkeypatch.setattr(search, "_resolve_runtime_filters", stop)
    with pytest.raises(search.typer.Exit):
        asyncio.run(search._diamond_search_async("p", "any", "any", 5, "out"))
    assert config.search.winners_count == 5
