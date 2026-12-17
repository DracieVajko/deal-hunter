"""Auto Deal Searcher - Typer app factory (thin command wiring)."""

from __future__ import annotations

import typer

from src.cli.commands import admin, alert_rules, research, search, status
from src.cli.commands.history import history_app
from src.cli.commands.schedule import schedule_app
from src.cli.commands.search import (
    SearchBrief,
    SearchOptions,
    SearchOutcome,
    _ask_async,
    _diamond_search_async,
    _search_async,
    run_async,
    run_search,
)
from src.cli.commands.update import update as update_fn
from src.config import load_config


def _load_config(*args, **kwargs):
    """Load config; the Cindy plugin bridge patches this attribute at runtime."""
    return load_config(*args, **kwargs)


app = typer.Typer(help="Auto Deal Searcher — find deals across marketplaces")
app.add_typer(history_app, name="history")
app.add_typer(schedule_app, name="schedule")
app.add_typer(alert_rules.alert_rule_app, name="alert-rule")
app.command(name="update")(update_fn)

for _command in (
    search.ask,
    search.run,
    search.diamond_search,
    search.search,
    search.discover_web,
    status.selector_health,
    status.local_state,
    status.browsers,
    status.sites,
    status.login_sites,
    status.config_check,
    status.llm_check,
    status.doctor,
    admin.schedule_install,
    admin.schedule_uninstall,
    admin.monitor,
    admin.watch,
    admin.cache,
    admin.dashboard,
    research.research_specs,
    research.find_replacement,
):
    app.command(name=_command.__name__.replace("_", "-"))(_command)


if __name__ == "__main__":
    app()
