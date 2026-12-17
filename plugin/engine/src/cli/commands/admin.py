"""Maintenance commands: schedule tasks, monitoring, cache, dashboard."""

from __future__ import annotations

import typer

from src.cli.commands.monitor import monitor as monitor_fn
from src.cli.commands.watch import watch as watch_fn
from src.cli.config_bridge import _load_config
from src.scheduler.tasks import install_schedule, uninstall_schedule


def schedule_install():
    """Install automated scheduled tasks (Windows Task Scheduler / cron).

    Deprecated: use ``python -m src.cli schedule install`` instead.
    """
    typer.echo(
        "DEPRECATED: `schedule-install` is legacy. Use `python -m src.cli schedule install`.",
        err=True,
    )
    config = _load_config()
    install_schedule(config)
    typer.echo("Scheduled tasks installed.")


def schedule_uninstall():
    """Remove automated scheduled tasks.

    Deprecated: use ``python -m src.cli schedule uninstall`` instead.
    """
    typer.echo(
        "DEPRECATED: `schedule-uninstall` is legacy. Use `python -m src.cli schedule uninstall`.",
        err=True,
    )
    uninstall_schedule()
    typer.echo("Scheduled tasks removed.")


def monitor(
    prompt_file: str | None = typer.Option(None, "--prompt-file", "-f", help="YAML file with prompt (auto mode)"),
    interval_hours: int = typer.Option(12, "--interval", "-i", help="Interval between runs in hours"),
    max_runs: int = typer.Option(0, "--max-runs", "-m", help="Maximum runs (0 = infinite)"),
    output_dir: str = typer.Option("reports/monitoring", "--output-dir", help="Output directory for reports"),
    price_drop_threshold: float = typer.Option(10.0, "--price-drop-threshold", help="Alert threshold for price drops (%)"),
):
    """Run continuous monitoring with intelligent change detection."""
    monitor_fn(prompt_file, interval_hours, max_runs, output_dir, price_drop_threshold)


def watch(
    urls: list[str] | None = typer.Option(None, "--url", "-u", help="Product URL to watch (repeatable)"),
    watchlist: str | None = typer.Option(None, "--watchlist", "-w", help="File with one URL per line"),
    output_dir: str = typer.Option("reports/watch", "--output-dir", help="Output directory"),
    alternatives: bool = typer.Option(True, "--alternatives/--no-alternatives", help="Search for 2-3 counter-products"),
):
    """Watch specific product URLs: track price/stock and find alternatives."""
    watch_fn(urls or [], watchlist, output_dir, alternatives)


def cache(
    stats: bool = typer.Option(False, "--stats", "-s", help="Show cache statistics"),
    clear: bool = typer.Option(False, "--clear", help="Clear all cache entries"),
):
    """Manage the search response cache."""
    from src.searcher.search_cache import SearchCache

    cache = SearchCache()

    if clear:
        count = cache.clear()
        typer.echo(f"Cleared {count} cache entr{'y' if count == 1 else 'ies'}")
        return

    if stats:
        s = cache.stats()
        typer.echo(f"Cache entries: {s['entries']}")
        typer.echo(f"Total cached deals: {s['total_deals']}")
        typer.echo(f"Cache directory: {s['cache_dir']}")
        typer.echo(f"TTL: {s['ttl_seconds']} seconds")
        return

    typer.echo("Use --stats or --clear")


def dashboard(
    port: int = typer.Option(8765, "--port", "-p", help="Port to serve the dashboard on"),
    results_dir: str = typer.Option("reports", "--results-dir", "-d", help="Results directory to serve"),
):
    """Start the web dashboard for viewing search results."""
    import webbrowser

    from src.dashboard.app import run_server

    typer.echo(f"Starting dashboard at http://127.0.0.1:{port} (serving {results_dir})")
    typer.echo("Press Ctrl+C to stop.")
    webbrowser.open(f"http://127.0.0.1:{port}")
    run_server(port=port, results_dir=results_dir)
