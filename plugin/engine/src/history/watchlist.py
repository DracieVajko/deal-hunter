"""Watchlist management - target price alerts, history tracking, personal watchlist."""

import hashlib
import json
import logging
from dataclasses import dataclass, field
from datetime import datetime, timedelta
from pathlib import Path
from typing import Optional

from src.domain.deal import Deal
from src.notifications import NotificationManager
from src.storage.manager import StorageManager
from src.utils.fileio import write_text_atomic

logger = logging.getLogger(__name__)


def _url_hash(url: str) -> str:
    """Short stable key for a watchlist URL.

    Not a security hash - SHA-256 is used anyway so the key cannot collide
    the way MD5 can, and 12 hex chars keep the JSON file readable.
    """
    return hashlib.sha256(url.encode("utf-8")).hexdigest()[:12]


@dataclass
class WatchlistItem:
    """Item on user's watchlist with target price and alerts."""
    url: str
    title: str
    target_price_eur: float
    current_price_eur: float | None = None
    condition: str = "any"
    category: str = "any"
    site_name: str = ""
    url_hash: str = ""
    added_at: str = field(default_factory=lambda: datetime.now().isoformat())
    last_checked: str | None = None
    last_price_eur: float | None = None
    price_history: list[dict] = field(default_factory=list)  # [{timestamp, price_eur, condition, site}]
    alert_enabled: bool = True
    alert_threshold_pct: float = 5.0  # alert when price drops >= this %
    target_price_reached: bool = False
    last_notified_price: float | None = None
    
    def __post_init__(self):
        if not self.url_hash:
            self.url_hash = _url_hash(self.url)


class WatchlistStorageError(Exception):
    """Raised when persisting the watchlist fails."""


class WatchlistManager:
    """Manages user's watchlist with price tracking and alerts."""
    
    STORAGE_FILE = "data/watchlist.json"
    
    def __init__(self, storage: "StorageManager | None" = None, notifications: "NotificationManager | None" = None, path=None):
        self.storage = storage
        self.notifications = notifications
        self.items: dict[str, WatchlistItem] = {}
        self._path = Path(path) if path is not None else Path(self.STORAGE_FILE)
        self._load()
    
    def _load(self):
        """Load watchlist from file.

        A file that cannot be read or parsed is moved aside to a ``.corrupt``
        backup instead of being ignored: ``_save`` raises on failure but
        rewrites the whole file, so leaving an unreadable file in place would
        let the next successful save destroy the only copy of the data.
        """
        path = self._path
        if not path.exists():
            return
        
        try:
            with open(path, encoding="utf-8") as f:
                data = json.load(f)
            
            for item_data in data.get("items", []):
                item = WatchlistItem(**item_data)
                # Re-key on load so entries saved with the old MD5 key migrate
                # transparently to the SHA-256 key.
                item.url_hash = _url_hash(item.url)
                self.items[item.url_hash] = item
        except Exception as e:
            backup = self._quarantine_unreadable(path)
            logger.warning(
                "Failed to load watchlist from %s (%s); moved it to %s",
                path, e, backup,
            )

    @staticmethod
    def _quarantine_unreadable(path: Path) -> Path:
        """Move an unreadable watchlist aside so a later save cannot clobber it.

        An existing backup is never overwritten; numbered backups are used
        instead. Raises :class:`WatchlistStorageError` when the file cannot
        be moved, so callers do not silently continue and overwrite it.
        """
        backup = path.with_name(f"{path.name}.corrupt")
        counter = 1
        while backup.exists():
            backup = path.with_name(f"{path.name}.corrupt.{counter}")
            counter += 1
        try:
            path.rename(backup)
        except OSError as exc:
            raise WatchlistStorageError(
                f"Could not preserve unreadable watchlist {path}: {exc}"
            ) from exc
        return backup
    
    def _save(self) -> bool:
        """Save watchlist to file."""
        path = self._path
        path.parent.mkdir(parents=True, exist_ok=True)

        data = {
            "items": [
                {
                    "url": item.url,
                    "title": item.title,
                    "target_price_eur": item.target_price_eur,
                    "current_price_eur": item.current_price_eur,
                    "condition": item.condition,
                    "category": item.category,
                    "site_name": item.site_name,
                    "url_hash": item.url_hash,
                    "added_at": item.added_at,
                    "last_checked": item.last_checked,
                    "last_price_eur": item.last_price_eur,
                    "price_history": item.price_history,
                    "alert_enabled": item.alert_enabled,
                    "alert_threshold_pct": item.alert_threshold_pct,
                    "target_price_reached": item.target_price_reached,
                    "last_notified_price": item.last_notified_price,
                }
                for item in self.items.values()
            ]
        }

        try:
            write_text_atomic(path, json.dumps(data, indent=2, ensure_ascii=False))
            return True
        except Exception as e:
            logger.error(f"Failed to save watchlist: {e}")
            raise WatchlistStorageError(str(e)) from e
    
    def add_item(
        self,
        url: str,
        title: str,
        target_price_eur: float = 0.0,
        condition: str = "any",
        category: str = "any",
        site_name: str = "",
        alert_threshold_pct: float = 5.0,
    ) -> "WatchlistItem":
        """Add item to watchlist."""
        url_hash = _url_hash(url)
        
        if url_hash in self.items:
            # Update existing
            item = self.items[url_hash]
            item.target_price_eur = target_price_eur
            item.condition = condition
            item.category = category
            item.site_name = site_name or (
                url.split("/")[2] if "://" in url else ""
            )
            item.alert_threshold_pct = alert_threshold_pct
            item.target_price_reached = False
            self._save()
            return item
        
        item = WatchlistItem(
            url=url,
            title=title,
            target_price_eur=target_price_eur,
            condition=condition,
            category=category,
            site_name=site_name or (url.split("/")[2] if "://" in url else ""),
            url_hash=_url_hash(url),
            alert_threshold_pct=alert_threshold_pct,
        )
        self.items[url_hash] = item
        self._save()
        return item
    
    def remove_item(self, url: str) -> bool:
        """Remove item from watchlist."""
        url_hash = _url_hash(url)
        if url_hash in self.items:
            del self.items[url_hash]
            self._save()
            return True
        return False
    
    def get_item(self, url: str) -> Optional["WatchlistItem"]:
        return self.items.get(_url_hash(url))
    
    def get_all(self) -> list["WatchlistItem"]:
        return list(self.items.values())

    async def check_prices(self, searcher, llm) -> list[dict]:
        """Check all watchlist items for price changes."""
        checked: list[dict] = []
        for item in self.items.values():
            if not item.alert_enabled:
                continue
            
            try:
                # Search for the item
                deals = await self._search_item(item, searcher)
                
                if not deals:
                    continue
                
                # Find best match
                best_match = self._find_best_match(item, deals)
                if not best_match:
                    continue
                
                # Update price history
                item.price_history.append({
                    "timestamp": datetime.now().isoformat(),
                    "price_eur": best_match.price_eur,
                    "condition": best_match.condition,
                    "site": best_match.site_name,
                })
                
                # Keep only last 100 entries
                if len(item.price_history) > 100:
                    item.price_history = item.price_history[-100:]
                
                previous_price = item.last_price_eur
                item.current_price_eur = best_match.price_eur
                item.last_checked = datetime.now().isoformat()

                # Check for price drop (compare against previous price)
                if previous_price is not None and best_match.price_eur < previous_price:
                    drop_pct = ((previous_price - best_match.price_eur) / previous_price) * 100

                    if drop_pct >= item.alert_threshold_pct and best_match.price_eur <= item.target_price_eur:
                        # Price dropped significantly AND at or below target
                        await self._send_alert(item, best_match, drop_pct)
                        item.target_price_reached = True
                        item.last_notified_price = best_match.price_eur

                # Update last price after comparison
                item.last_price_eur = best_match.price_eur

                # Check if target price reached
                if best_match.price_eur <= item.target_price_eur and not item.target_price_reached:
                    item.target_price_reached = True
                    await self._send_target_reached_alert(item, best_match)
                
                self._save()
                checked.append({
                    "url": item.url,
                    "title": item.title,
                    "price_eur": item.current_price_eur,
                    "previous_price_eur": previous_price,
                    "target_price_eur": item.target_price_eur,
                    "target_reached": item.target_price_reached,
                })
                
            except Exception as e:
                logger.error(f"Error checking price for {item.title}: {e}")
        
        return checked
    
    async def _search_item(self, item: "WatchlistItem", searcher=None) -> list[Deal]:
        """Search for a watchlist item with the searcher passed by the caller."""
        if searcher is None:
            return []
        return await searcher.search(
            item.title,
            condition=item.condition,
            category=item.category,
        )
    
    def _find_best_match(self, item: "WatchlistItem", deals: list[Deal]) -> Deal | None:
        """Find best matching deal from search results."""
        # Simple matching by title similarity
        best_match = None
        best_score = 0.0
        
        for deal in deals:
            # Simple title similarity
            title_words = set(item.title.lower().split())
            deal_words = set(deal.title.lower().split())
            common = len(title_words & deal_words)
            score = common / len(title_words | deal_words) if title_words else 0
            
            if score > 0.5 and score > best_score:
                best_score = score
                best_match = deal
        
        return best_match
    
    async def _send_alert(self, item, deal, drop_pct: float):
        """Send price drop alert through the configured notification manager."""
        if not self.notifications:
            return
        from src.notifications.base import Alert

        alert = Alert(
            title=f"Price drop: {item.title}",
            message=(
                f"{deal.title} dropped {drop_pct:.1f}% to {deal.price_eur:.2f} EUR "
                f"(target {item.target_price_eur:.2f} EUR) on {deal.site_name}"
            ),
            severity="info",
            metadata={"url": item.url, "deal_url": deal.url, "drop_pct": drop_pct},
        )
        await self.notifications.send_alert(alert)

    async def _send_target_reached_alert(self, item, deal):
        """Send alert when target price reached."""
        if not self.notifications:
            return
        from src.notifications.base import Alert

        alert = Alert(
            title=f"Target price reached: {item.title}",
            message=(
                f"{deal.title} is now {deal.price_eur:.2f} EUR "
                f"(target {item.target_price_eur:.2f} EUR) on {deal.site_name}"
            ),
            severity="info",
            metadata={"url": item.url, "deal_url": deal.url},
        )
        await self.notifications.send_alert(alert)

    def record_check(self, url: str, price: float | None, when: str | None = None):
        """Record one price check for a watched item.

        Returns the item, or None when the URL is not on the list.
        """
        item = self.get_item(url)
        if item is None:
            return None
        stamp = when or datetime.now().isoformat()
        item.last_checked = stamp
        if price is not None:
            item.last_price_eur = price
            item.current_price_eur = price
            item.price_history.append(
                {
                    "timestamp": stamp,
                    "price_eur": price,
                    "condition": item.condition,
                    "site": item.site_name,
                }
            )
            if item.target_price_eur:
                item.target_price_reached = price <= item.target_price_eur
        self._save()
        return item

    def get_items_below_price(self, max_price: float) -> list:
        """Get all items currently below a price threshold."""
        results = []
        for item in self.items.values():
            if item.current_price_eur and item.current_price_eur <= max_price:
                results.append({
                    "title": item.title,
                    "price": item.current_price_eur,
                    "target": item.target_price_eur,
                    "url": item.url,
                })
        return sorted(results, key=lambda x: x["price"])
    
    def get_price_trend(self, url: str, days: int = 30) -> dict:
        """Get price trend for an item."""
        item = self.get_item(url)
        if not item or not item.price_history:
            return {"trend": "insufficient_data"}
        
        recent = [p for p in item.price_history if p["timestamp"] >= (datetime.now() - timedelta(days=days)).isoformat()]
        
        if len(recent) < 2:
            return {"trend": "insufficient_data"}
        
        prices = [p["price_eur"] for p in recent]
        first, last = prices[0], prices[-1]
        change = ((last - first) / first) * 100
        
        return {
            "trend": "dropping" if change <= -5 else "rising" if change >= 5 else "stable",
            "change_pct": round(change, 2),
            "min_price": min(p["price_eur"] for p in recent),
            "max_price": max(p["price_eur"] for p in recent),
            "avg_price": sum(p["price_eur"] for p in recent) / len(recent),
            "data_points": len(recent),
        }

