"""Visual regression for the dashboard.

Compares screenshots against committed baselines for the critical screens at
the standard widths, in light and dark mode. Skips when Playwright or Pillow
is unavailable. Regenerate the baselines with UPDATE_BASELINES=1.
"""

from __future__ import annotations

import io
import json
import os
import threading
from pathlib import Path

import pytest

playwright_api = pytest.importorskip("playwright.sync_api")
Image = pytest.importorskip("PIL.Image")
ImageChops = pytest.importorskip("PIL.ImageChops")

from src.dashboard.app import create_server  # noqa: E402

BASELINE_DIR = Path(__file__).parent / "visual_baseline"
WIDTHS = (375, 768, 1280, 1920)
MAX_DIFF_RATIO = 0.005  # 0.5 % of pixels may differ (font rasterisation)


def _seed(results_dir: Path) -> None:
    results_dir.mkdir(parents=True, exist_ok=True)
    payload = {
        "prompt": "RTX 3060 under 250 EUR",
        "generated_at": "2026-12-15T12:00:00Z",
        "filtered_out_count": 2,
        "price_alerts": [],
        "deals": [{
            "rank": 1, "title": "Asus RTX 3060 12GB", "site_name": "bazos",
            "price_eur": 230.0, "effective_price_eur": 235.0, "condition": "used",
            "score": 0.82, "verdict": "buy",
            "url": "https://pc.bazos.sk/inzerat/1/x.php", "domain": "gpu",
        }],
    }
    (results_dir / "results_20261215_120000_rtx-3060.json").write_text(
        json.dumps(payload), encoding="utf-8")


@pytest.fixture(scope="module")
def dashboard_url(tmp_path_factory):
    results = tmp_path_factory.mktemp("visual") / "results"
    _seed(results)
    srv = create_server(0, str(results))
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    yield f"http://127.0.0.1:{srv.server_address[1]}"
    srv.shutdown()
    srv.server_close()


@pytest.fixture(scope="module")
def browser():
    with playwright_api.sync_playwright() as p:
        try:
            b = p.chromium.launch()
        except Exception as exc:
            pytest.skip(f"chromium unavailable: {exc}")
        yield b
        b.close()


@pytest.mark.parametrize("scheme", ["light", "dark"])
@pytest.mark.parametrize("width", WIDTHS)
def test_index_visual(dashboard_url, browser, width, scheme):
    _assert_matches(dashboard_url + "/", browser, f"index-{width}-{scheme}", width, scheme)


@pytest.mark.parametrize("scheme", ["light", "dark"])
@pytest.mark.parametrize("width", WIDTHS)
def test_detail_visual(dashboard_url, browser, width, scheme):
    _assert_matches(dashboard_url + "/run/20261215_120000/rtx-3060", browser,
                    f"detail-{width}-{scheme}", width, scheme)


def _assert_matches(url: str, browser, name: str, width: int, scheme: str) -> None:
    page = browser.new_page(viewport={"width": width, "height": 900})
    try:
        page.emulate_media(color_scheme=scheme)
        page.goto(url)
        shot = page.screenshot(full_page=True)
    finally:
        page.close()

    BASELINE_DIR.mkdir(exist_ok=True)
    baseline_path = BASELINE_DIR / f"{name}.png"

    if os.environ.get("UPDATE_BASELINES") == "1":
        baseline_path.write_bytes(shot)
        pytest.skip(f"baseline written: {baseline_path.name} (re-run to compare)")
    if not baseline_path.exists():
        pytest.fail(f"missing visual baseline {baseline_path.name}; run UPDATE_BASELINES=1 to regenerate")

    current = Image.open(io.BytesIO(shot)).convert("RGB")
    baseline = Image.open(baseline_path).convert("RGB")
    assert current.size == baseline.size, f"{name}: size changed {baseline.size} -> {current.size}"

    diff = ImageChops.difference(current, baseline).convert("L")
    changed = sum(1 for px in diff.getdata() if px > 12)
    ratio = changed / (current.size[0] * current.size[1])
    assert ratio <= MAX_DIFF_RATIO, (
        f"{name}: {ratio:.2%} of pixels changed (limit {MAX_DIFF_RATIO:.2%}); "
        f"run UPDATE_BASELINES=1 if the change is intended")
