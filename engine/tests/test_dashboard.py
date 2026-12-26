"""Tests for the dashboard data module."""

import json

from src.dashboard.data import ResultsStore


def _write_result(tmp_path, timestamp, slug, prompt, deals, price_alerts=None):
    results_dir = tmp_path / "results"
    results_dir.mkdir(exist_ok=True)
    data = {
        "prompt": prompt,
        "generated_at": f"{timestamp}T120000Z",
        "count": len(deals),
        "deals": deals,
        "filtered_out_count": 0,
        "price_alerts": price_alerts or [],
    }
    path = results_dir / f"results_{timestamp}_{slug}.json"
    path.write_text(json.dumps(data), encoding="utf-8")
    return path


def test_list_runs_empty(tmp_path):
    store = ResultsStore(tmp_path / "results")
    assert store.list_runs() == []


def test_list_runs_sorted_by_timestamp(tmp_path):
    _write_result(tmp_path, "20261101_120000", "run-a", "prompt a", [{"title": "A", "price_eur": 100}])
    _write_result(tmp_path, "20261103_120000", "run-b", "prompt b", [{"title": "B", "price_eur": 200}, {"title": "C", "price_eur": 300}])
    _write_result(tmp_path, "20261102_120000", "run-c", "prompt c", [])

    store = ResultsStore(tmp_path / "results")
    runs = store.list_runs()
    assert len(runs) == 3
    assert runs[0].timestamp == "20261103_120000"
    assert runs[0].prompt == "prompt b"
    assert runs[1].timestamp == "20261102_120000"
    assert runs[2].timestamp == "20261101_120000"


def test_list_runs_deal_counts(tmp_path):
    _write_result(tmp_path, "20261101_120000", "run-a", "prompt a", [{"title": "A", "price_eur": 100}])
    _write_result(tmp_path, "20261102_120000", "run-b", "prompt b", [{"title": "B", "price_eur": 200}, {"title": "C", "price_eur": 300}])

    store = ResultsStore(tmp_path / "results")
    runs = store.list_runs()
    assert runs[0].deal_count == 2
    assert runs[1].deal_count == 1


def test_get_run(tmp_path):
    _write_result(tmp_path, "20261101_120000", "run-a", "prompt a", [{"title": "A", "price_eur": 100, "site_name": "bazos", "condition": "used", "score": 85.0, "verdict": "buy", "url": "https://a.com", "domain": "electronics", "effective_price_eur": 100}])

    store = ResultsStore(tmp_path / "results")
    run = store.get_run("20261101_120000", "run-a")
    assert run is not None
    assert run.slug == "run-a"
    assert run.prompt == "prompt a"
    assert run.deal_count == 1
    assert run.deals[0].title == "A"
    assert run.deals[0].price_eur == 100.0
    assert run.deals[0].effective_price_eur == 100.0
    assert run.deals[0].condition == "used"
    assert run.deals[0].score == 85.0
    assert run.deals[0].verdict == "buy"
    assert run.deals[0].url == "https://a.com"


def test_get_run_missing(tmp_path):
    store = ResultsStore(tmp_path / "results")
    assert store.get_run("20261101_120000", "nonexistent") is None


def test_list_runs_missing_directory(tmp_path):
    store = ResultsStore(tmp_path / "nonexistent")
    assert store.list_runs() == []


def test_run_path_wildcards_are_rejected():
    """URL segments reach a glob pattern - wildcards and traversal must 404."""
    import threading
    import urllib.error
    import urllib.request

    from src.dashboard.app import create_server

    srv = create_server(0, "results")
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{srv.server_address[1]}"
    try:
        for path in ("/run/20261215_120000/*", "/run/20261215_120000/[a-z]*",
                     "/run/../../etc/passwd", "/run/20261215_120000/.."):
            try:
                urllib.request.urlopen(base + path, timeout=5)
                status = 200
            except urllib.error.HTTPError as exc:
                status = exc.code
            assert status == 404, f"{path} returned {status}"
    finally:
        srv.shutdown()
        srv.server_close()


def test_security_headers_present():
    import threading
    import urllib.request

    from src.dashboard.app import create_server

    srv = create_server(0, "results")
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{srv.server_address[1]}/", timeout=5) as resp:
            headers = resp.headers
            assert "default-src 'none'" in headers["Content-Security-Policy"]
            assert headers["X-Content-Type-Options"] == "nosniff"
            assert headers["X-Frame-Options"] == "DENY"
            assert "Python/" not in headers["Server"]
    finally:
        srv.shutdown()
        srv.server_close()


def test_detail_page_escapes_condition_and_verdict():
    from src.dashboard.app import _detail_page
    from src.dashboard.data import DealSummary, SearchRun
    from pathlib import Path

    run = SearchRun(
        timestamp="20261215_120000",
        slug="xss",
        prompt="test",
        generated_at="2026-12-15T12:00:00Z",
        deal_count=1,
        filtered_out_count=0,
        site_count=1,
        path=Path("results_20261215_120000_xss.json"),
        deals=[DealSummary(
            rank=1, title="Deal", site_name="bazos", price_eur=10.0,
            effective_price_eur=10.0,
            condition='<script>alert("c")</script>',
            score=1.0, verdict='<img src=x onerror="alert(1)">',
            url="https://example.test", domain="generic",
        )],
    )
    html_out = _detail_page(run)
    assert '<script>alert("c")</script>' not in html_out
    assert '&lt;script&gt;alert(&quot;c&quot;)&lt;/script&gt;' in html_out
    assert '<img src=x onerror="alert(1)">' not in html_out
    assert "&lt;img src=x onerror=" in html_out.lower()


def test_candidate_lists_beside_a_report_do_not_break_the_index(tmp_path):
    path = _write_result(tmp_path, "20261101_120000", "run-a", None, [{"title": "A", "price_eur": 1}])
    path.with_name(path.stem + "-candidates.json").write_text('[{"url": "https://a.example"}]', encoding="utf-8")

    runs = ResultsStore(tmp_path / "results").list_runs()
    assert [run.slug for run in runs] == ["run-a"]
    assert runs[0].prompt == "run-a"


def test_detail_page_names_each_deal_and_fits_a_phone(tmp_path):
    from src.dashboard.app import _detail_page

    _write_result(tmp_path, "20261101_120000", "run-a", "p", [{"rank": 1, "title": "Mini <PC>", "price_eur": 1}])
    page = _detail_page(ResultsStore(tmp_path / "results").list_runs()[0])
    assert "<h3>#1 Mini &lt;PC&gt;</h3>" in page
    assert 'name="viewport"' in page
