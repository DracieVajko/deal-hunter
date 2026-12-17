"""CLI wiring: --country and --max-sites must reach the search."""

import importlib

import pytest
from typer.testing import CliRunner

from src.cli import app
from src.config.models import AppConfig

app_module = importlib.import_module("src.cli.app")
search_module = importlib.import_module("src.cli.commands.search")

runner = CliRunner()


class _StubLLM:
    def __init__(self, *args, **kwargs):
        pass

    async def extract_search_filters(self, prompt):
        return {}


class _StubResult:
    deals = []
    sites = []
    results_dir = "d"
    json_path = "j"
    md_path = "m"


@pytest.fixture
def captured(monkeypatch, tmp_path):
    calls = {}
    config = AppConfig()
    config.output.directory = str(tmp_path)
    monkeypatch.setattr(app_module, "load_config", lambda *a, **k: config)
    monkeypatch.setattr(search_module, "LLMClient", _StubLLM)
    monkeypatch.setattr(search_module, "SearcherDealStrategy", lambda: object())

    async def fake_build_context(cfg, **kwargs):
        calls["country"] = cfg.search.user_country
        calls["max_sites"] = cfg.search.max_sites
        return object()

    async def fake_run_pipeline(*args, **kwargs):
        calls["sites"] = args[4]
        return _StubResult()

    monkeypatch.setattr(search_module, "build_context", fake_build_context)
    monkeypatch.setattr(search_module, "run_pipeline", fake_run_pipeline)
    return calls


def test_country_and_max_sites_reach_the_run_command(captured):
    result = runner.invoke(
        app,
        ["run", "--prompt", "notebook", "--country", "cz", "--max-sites", "3"],
    )
    assert result.exit_code == 0, result.output
    assert (captured["country"], captured["max_sites"]) == ("CZ", 3)


def test_country_and_max_sites_reach_the_search_command(captured):
    result = runner.invoke(
        app,
        ["search", "--prompt", "notebook", "--country", "DE", "--max-sites", "5"],
    )
    assert result.exit_code == 0, result.output
    assert (captured["country"], captured["max_sites"]) == ("DE", 5)


def test_run_command_defaults(captured):
    result = runner.invoke(app, ["run", "--prompt", "notebook"])
    assert result.exit_code == 0, result.output
    assert (captured["country"], captured["max_sites"]) == ("SK", 0)


def test_sites_reach_the_run_command(captured):
    result = runner.invoke(
        app, ["run", "--prompt", "notebook", "--sites", "alza,bazos"]
    )
    assert result.exit_code == 0, result.output
    assert captured["sites"] == ["alza", "bazos"]
