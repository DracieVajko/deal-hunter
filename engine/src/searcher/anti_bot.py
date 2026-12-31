"""Anti-bot handling for Playwright scraping.

Provides stealth browser context configuration, Cloudflare/anti-bot challenge
detection, and retry-with-backoff logic. Blocked sites are skipped gracefully
rather than failing the entire search.
"""

from __future__ import annotations

import asyncio
import logging

from playwright.async_api import Page

logger = logging.getLogger(__name__)

# Markers that indicate an interstitial rather than real search results.
# This is the single merged list used by both adapters and the Playwright
# searcher (union of the former adapter and anti-bot lists). Cloudflare
# interstitials are kept mapped to "cloudflare challenge".
BLOCK_MARKERS = [
    ("just a moment", "cloudflare challenge"),
    ("checking your browser", "cloudflare challenge"),
    ("enable javascript and cookies", "cloudflare challenge"),
    ("attention required", "cloudflare challenge"),
    ("testchallengepage", "cloudflare challenge"),
    ("are you a robot", "captcha"),
    ("unusual traffic", "rate limited"),
    ("pardon our interruption", "bot block"),
    ("something went wrong on our end", "ebay bot block"),
    ("_____tmd_____", "aliExpress anti-bot challenge"),
    ("x5secdata", "aliExpress anti-bot challenge"),
    ("verify you are human", "human verification"),
    ("access denied", "access denied"),
]


async def detect_block(page: Page) -> str | None:
    """Detect if the current page shows an anti-bot/challenge page.

    The URL, title and content are read independently so a page that cannot
    provide one of them can still be judged on the others. Markers are
    matched against every readable signal.

    Policy for unreadable pages: when none of the three signals can be read
    the page is treated as blocked (``"unreadable page"``), never as clean -
    a retry must not assume an unreadable page succeeded.

    Returns the block reason string, or None if the page looks normal.
    """
    signals: list[str] = []
    readable = False

    try:
        signals.append(str(page.url or "").lower())
        readable = True
    except Exception:  # noqa: BLE001 - page may already be closed
        pass
    try:
        signals.append(str(await page.title() or "").lower())
        readable = True
    except Exception:  # noqa: BLE001 - page may already be closed
        pass
    try:
        signals.append(str(await page.content() or "").lower())
        readable = True
    except Exception:  # noqa: BLE001 - content may not be readable
        pass

    if not readable:
        return "unreadable page"

    combined = " ".join(signals)
    for marker, reason in BLOCK_MARKERS:
        if marker in combined:
            return reason
    return None


async def retry_with_backoff(
    page: Page,
    max_attempts: int = 3,
    base_delay: float = 2.0,
) -> bool:
    """Retry an action with exponential backoff when anti-bot is detected.

    Returns True if the action succeeded (no block detected), False if
    blocked after all attempts.
    """
    for attempt in range(max_attempts):
        block_reason = await detect_block(page)
        if not block_reason:
            return True
        logger.warning(
            "Anti-bot detected (%s), attempt %d/%d, retrying in %.fs",
            block_reason, attempt + 1, max_attempts, base_delay * (2 ** attempt),
        )
        await asyncio.sleep(base_delay * (2 ** attempt))
        try:
            await page.reload(wait_until="domcontentloaded")
        except Exception:
            pass
    return False
