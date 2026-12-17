"""Status and diagnostics commands."""

from __future__ import annotations

import asyncio

import typer

from src.cli.config_bridge import _load_config
from src.diagnostics.doctor import Doctor, print_doctor_results
from src.llm.client import LLMClient
from src.llm.health import run_checks as run_llm_checks
from src.searcher.deal_strategy import SearcherDealStrategy


def selector_health(
    limit: int = typer.Option(20, "--limit", "-n", help="How many recent events to show"),
    summary: bool = typer.Option(False, "--summary", help="Show the aggregate summary only"),
):
    """Show recent selector-health events and the per-site summary."""
    from src.diagnostics.selector_health import SelectorHealthTracker

    tracker = SelectorHealthTracker()

    if not summary:
        events = SelectorHealthTracker.read_events(limit)
        if not events:
            typer.echo("No selector health events recorded yet.")
        else:
            typer.echo(f"\nRecent selector-health events (last {len(events)}):")
            typer.echo(f"{'timestamp':<26} {'site':<14} {'ok':<4} {'deals':>6} {'ms':>9}  blocked")
            typer.echo("-" * 86)
            for e in events:
                typer.echo(
                    f"{e['ts']:<26} {e['site']:<14} "
                    f"{'yes' if e['success_rate'] > 0 else 'no':<4} "
                    f"{e['avg_deals_per_search']:>6} {e['latency_ms']:>9}  {e['blocked']}"
                )

    summary_data = tracker.get_summary()
    typer.echo(f"\nSelector health summary: {summary_data['healthy_sites']}/{summary_data['total_sites']} healthy")
    for site_name, data in summary_data["sites"].items():
        mark = "OK " if data["is_healthy"] else "BAD"
        typer.echo(
            f"  [{mark}] {site_name:<14} {data['success_rate']:>6.1%} success  "
            f"{data['consecutive_failures']} consecutive failures  "
            f"{data['avg_deals']} avg deals"
        )


def local_state():
    """Show what is resident in the local LLM backends (read-only).

    Loads and unloads nothing. Use this to check whether another model is
    occupying LM Studio or Ollama before starting a run.
    """

    llm = LLMClient(_load_config(), deal_strategy=SearcherDealStrategy())
    typer.echo(llm.describe_local_state())

    coord = llm._coordinator
    if coord is None:
        return
    our = {model.model for model in llm.llm_config.local}
    foreign = coord.foreign_models(our)
    typer.echo(f"\npolicy      : {coord.policy}")
    typer.echo(f"quiet window: {coord.quiet_seconds}s")
    if foreign:
        typer.echo("foreign models resident (we would wait, then unload after quiet):")
        for m in foreign:
            typer.echo(f"  - {m}")
    else:
        typer.echo("no foreign model resident — local backend is free")


def browsers():
    """List the browsers detected on this machine and which one is selected."""
    from src.browser.browsers import REGISTRY, detect_all, resolve

    cfg = _load_config()
    typer.echo("\nDetected browsers:\n")
    found = {p.id: exe for p, exe in detect_all()}
    for profile in REGISTRY:
        exe = found.get(profile.id)
        mark = "installed" if exe else "not found"
        cdp = "CDP attach OK" if profile.supports_cdp else "no CDP (launch only)"
        typer.echo(f"  {profile.id:<10} {profile.name:<26} {mark:<10} {cdp}")
        if exe:
            typer.echo(f"             {exe}")

    try:
        exe, label = resolve(cfg.browser.browser_id, cfg.browser.browser_executable)
        typer.echo(f"\nSelected: {label}")
        typer.echo(f"           {exe or '(Playwright bundled Chromium)'}")
    except ValueError as e:
        typer.echo(f"\nSelection problem: {e}", err=True)
        raise typer.Exit(1) from None

    typer.echo('\nSet it in config.yaml under "browser: browser_id".')


def sites(
    all_sites: bool = typer.Option(False, "--all", help="Include disabled sites"),
    status: str | None = typer.Option(None, "--status", help="Filter by registry status"),
):
    """List catalogue sites, enabled state and profile readiness."""
    from src.searcher.site_profiles import load_profiles
    from src.searcher.site_registry import SITES

    config = _load_config()
    enabled = {site.name for site in config.search.websites if site.enabled}
    profiles = load_profiles()
    rows = []
    for spec in SITES:
        if status and spec.status != status:
            continue
        if not all_sites and spec.id not in enabled:
            continue
        profile = profiles.get(spec.id)
        rows.append(
            (
                spec.id,
                spec.status,
                "enabled" if spec.id in enabled else "disabled",
                "ready" if profile and profile.is_runtime_ready else "none",
                spec.name,
            )
        )
    if not rows:
        typer.echo("No sites match.")
        return
    typer.echo(f"{'id':<18} {'status':<12} {'config':<10} {'profile':<8} name")
    for site_id, site_status, config_state, profile_state, name in rows:
        typer.echo(
            f"{site_id:<18} {site_status:<12} {config_state:<10} "
            f"{profile_state:<8} {name}"
        )


def login_sites():
    """List sites that need a manual login and which sessions are saved."""
    from src.searcher.adapters import ADAPTER_REGISTRY
    from src.searcher.sessions import has_session

    cfg = _load_config()
    configured = {s.strip().lower() for s in cfg.browser.login_sites}
    needed = configured | {name for name, cls in ADAPTER_REGISTRY.items()
                            if getattr(cls, "requires_login", False)}

    typer.echo("\nSites needing a manual login:\n")
    for site in sorted(needed):
        state = "session saved" if has_session(site) else "NOT logged in"
        typer.echo(f"  {site:<12} {state}")
    typer.echo("\nLog in with:  python scripts/login.py --site <id>")
    typer.echo("Verify with:  python scripts/login.py --site <id> --check")


def config_check():
    """Validate config.yaml against schema."""
    config = _load_config()
    typer.echo("✅ Config valid")
    typer.echo(f"  Sites enabled: {[s.name for s in config.search.websites if s.enabled]}")
    typer.echo(f"  LLM local: {config.llm.local[0].type if config.llm.local else 'none'}")
    typer.echo(f"  Winners: {config.search.winners_count}")


def llm_check(
    prompt: str = typer.Option("Reply with OK.", "--prompt", help="Probe prompt"),
    timeout: float = typer.Option(20.0, "--timeout", help="Per cloud provider timeout (s)"),
    local_timeout: float = typer.Option(
        10.0, "--local-timeout", help="Per local provider timeout (s)"
    ),
    local: bool = typer.Option(True, "--local/--no-local", help="Probe local models"),
    cloud: bool = typer.Option(True, "--cloud/--no-cloud", help="Probe cloud APIs"),
):
    """Probe every configured LLM provider and show which ones actually work."""
    config = _load_config()
    statuses = asyncio.run(
        run_llm_checks(
            config,
            local=local,
            cloud=cloud,
            request_timeout=timeout,
            local_timeout=local_timeout,
            prompt=prompt,
        )
    )
    if not statuses:
        typer.echo(
            "No LLM providers configured (llm.local / llm.api_fallback in config.yaml)."
        )
        raise typer.Exit(code=1)

    typer.echo(f"{'provider':<12} {'kind':<6} {'status':<8} {'latency':>8}  model")
    typer.echo("-" * 60)
    for status in statuses:
        latency = f"{status.latency:.2f}s" if status.latency else "-"
        typer.echo(
            f"{status.provider:<12} {status.kind:<6} {status.status:<8} "
            f"{latency:>8}  {status.model}"
        )
        if status.detail:
            typer.echo(f"{'':<12} {status.detail}")
        if status.hint:
            typer.echo(f"{'':<12} hint: {status.hint}")

    healthy = sum(1 for status in statuses if status.ok)
    typer.echo("")
    typer.echo(f"{healthy}/{len(statuses)} providers healthy")
    if healthy == 0:
        raise typer.Exit(code=1)


def doctor(
    site: str | None = typer.Option(None, "--site", "-s", help="Check specific site only"),
    offline: bool = typer.Option(False, "--offline", help="Check config only, no network"),
):
    """Run site health diagnostics."""
    asyncio.run(doctor_async(site, offline))


async def doctor_async(site: str | None, offline: bool):
    config = _load_config()
    doctor = Doctor(config)
    
    if site:
        result = await doctor.check_site(site, live=not offline)
        print_doctor_results([result])
    else:
        results = await doctor.check_all(live=not offline)
        print_doctor_results(results)
