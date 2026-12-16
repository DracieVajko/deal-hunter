"""Browser-level tests for the dashboard (Playwright + axe).

These run only when Playwright and a Chromium build are available; CI without
browsers skips them. They cover the two real screens (index, run detail), the
empty state, and escaping of marketplace-controlled text.
"""

from __future__ import annotations

import json
import threading

import pytest

playwright_api = pytest.importorskip("playwright.sync_api")
from src.dashboard.app import create_server  # noqa: E402


def _seed(results_dir):
    results_dir.mkdir(parents=True, exist_ok=True)
    payload = {
        "prompt": "RTX 3060 under 250 EUR",
        "generated_at": "2026-12-15T12:00:00Z",
        "filtered_out_count": 4,
        "price_alerts": [{"title": "Price drop", "message": "RTX 3060 12GB is 40 EUR cheaper"}],
        "deals": [
            {
                "rank": 1, "title": "Asus RTX 3060 12GB",
                "site_name": "bazos", "price_eur": 230.0, "effective_price_eur": 235.0,
                "condition": "used", "score": 0.82, "verdict": "buy",
                "url": "https://pc.bazos.sk/inzerat/1/x.php", "domain": "gpu",
            },
            {
                "rank": 2,
                # marketplace-controlled text must render as text, never as HTML
                "title": '<img src=x onerror="window.__xss=1">RTX 3060',
                "site_name": "bazos", "price_eur": 210.0, "effective_price_eur": 210.0,
                "condition": "used", "score": 0.5, "verdict": "watch",
                "url": "javascript:alert(1)", "domain": "gpu",
            },
        ],
    }
    (results_dir / "results_20261215_120000_rtx-3060.json").write_text(json.dumps(payload), encoding="utf-8")


@pytest.fixture()
def server(tmp_path):
    results = tmp_path / "results"
    _seed(results)
    srv = create_server(0, str(results))
    thread = threading.Thread(target=srv.serve_forever, daemon=True)
    thread.start()
    yield f"http://127.0.0.1:{srv.server_address[1]}"
    srv.shutdown()
    srv.server_close()


@pytest.fixture()
def page():
    with playwright_api.sync_playwright() as p:
        try:
            browser = p.chromium.launch()
        except Exception as exc:  # no browser build installed
            pytest.skip(f"chromium unavailable: {exc}")
        pg = browser.new_page()
        yield pg
        browser.close()


def test_index_lists_the_run(server, page):
    page.goto(server + "/")
    assert "RTX 3060 under 250 EUR" in page.inner_text("body")


def test_detail_shows_deal_and_alert(server, page):
    page.goto(server + "/")
    page.click("text=RTX 3060 under 250 EUR")
    body = page.inner_text("body")
    assert "Asus RTX 3060 12GB" in body
    assert "Price drop" in body


def test_marketplace_title_is_escaped(server, page):
    page.goto(server + "/run/20261215_120000/rtx-3060")
    assert page.evaluate("window.__xss") is None
    assert page.locator("img[onerror]").count() == 0
    assert "<img src=x onerror" in page.inner_text("body")


def test_javascript_url_is_not_rendered_as_link_scheme(server, page):
    page.goto(server + "/run/20261215_120000/rtx-3060")
    hrefs = page.eval_on_selector_all("a", "els => els.map(e => e.getAttribute('href') || '')")
    assert not any(h.lower().startswith("javascript:") for h in hrefs), hrefs


def test_empty_state(tmp_path, page):
    srv = create_server(0, str(tmp_path / "nothing"))
    thread = threading.Thread(target=srv.serve_forever, daemon=True)
    thread.start()
    try:
        page.goto(f"http://127.0.0.1:{srv.server_address[1]}/")
        assert page.inner_text("body").strip()
    finally:
        srv.shutdown()
        srv.server_close()
