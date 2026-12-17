"""Price alert rule commands (alert-rule sub-app)."""

from __future__ import annotations

import asyncio

import typer

from src.cli.config_bridge import _load_config
from src.cli.search_service import build_notification_manager
from src.storage.manager import StorageManager


alert_rule_app = typer.Typer()


@alert_rule_app.command("add")
def alert_rule_add(
    url: str = typer.Option(..., "--url", "-u", help="Product URL"),
    title: str = typer.Option(..., "--title", "-t", help="Item title"),
    target_price: float = typer.Option(..., "--target-price", help="Target price in EUR"),
    condition: str = typer.Option("any", "--condition", "-c", help="Condition filter"),
    channels: str | None = typer.Option(None, "--channels", help="Comma-separated channel names"),
    cooldown_minutes: int = typer.Option(60, "--cooldown-minutes", help="Cooldown in minutes"),
):
    """Add a price alert rule."""

    config = _load_config()
    storage = StorageManager(config.storage.db_path)
    ch_list = [c.strip() for c in channels.split(",")] if channels else []
    storage.save_price_alert_rule(
        url, title, target_price, condition=condition, channels=ch_list,
        cooldown_minutes=cooldown_minutes,
    )
    typer.echo(f"Alert rule added for {url} (target {target_price} EUR)")


@alert_rule_app.command("list")
def alert_rule_list():
    """List price alert rules."""

    config = _load_config()
    storage = StorageManager(config.storage.db_path)
    rules = storage.list_price_alert_rules(active_only=False)
    if not rules:
        typer.echo("No alert rules.")
        return
    typer.echo("Price alert rules:")
    for r in rules:
        state = "active" if r["is_active"] else "inactive"
        typer.echo(
            f"  {r['url']} — {r['title']} <= {r['target_price_eur']} EUR "
            f"[{state}, cooldown {r['cooldown_minutes']}min, channels {r['channels']}]"
        )


@alert_rule_app.command("remove")
def alert_rule_remove(
    url: str = typer.Option(..., "--url", "-u", help="Product URL"),
):
    """Remove an alert rule by URL."""

    config = _load_config()
    storage = StorageManager(config.storage.db_path)
    ok = storage.remove_price_alert_rule(url)
    typer.echo(f"Removed rule for {url}" if ok else f"No rule for {url}")


@alert_rule_app.command("enable")
def alert_rule_enable(
    url: str = typer.Option(..., "--url", "-u", help="Product URL"),
):
    """Enable an alert rule by URL."""

    config = _load_config()
    storage = StorageManager(config.storage.db_path)
    ok = storage.set_rule_active(url, True)
    typer.echo(f"Rule for {url} enabled" if ok else f"No rule for {url}")


@alert_rule_app.command("disable")
def alert_rule_disable(
    url: str = typer.Option(..., "--url", "-u", help="Product URL"),
):
    """Disable an alert rule by URL."""

    config = _load_config()
    storage = StorageManager(config.storage.db_path)
    ok = storage.set_rule_active(url, False)
    typer.echo(f"Rule for {url} disabled" if ok else f"No rule for {url}")


@alert_rule_app.command("evaluate")
def alert_rule_evaluate():
    """Evaluate all active alert rules and send triggered alerts now."""
    config = _load_config()
    storage = StorageManager(config.storage.db_path)
    notification_manager = build_notification_manager(config)
    from src.intelligence.price_tracker import AlertRuleEngine

    engine = AlertRuleEngine(storage, notification_manager)
    alerts = asyncio.run(engine.evaluate_rules())
    typer.echo(f"Evaluated rules; {len(alerts)} alert(s) triggered.")
