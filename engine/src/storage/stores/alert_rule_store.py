"""Persistence store mixin: alert_rule_store."""

from __future__ import annotations

import json
from src.utils.time import utcnow_iso


from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from src.storage.stores.host import DatabaseHost as _Host
else:
    _Host = object


class AlertRuleStoreMixin(_Host):
    def save_price_alert_rule(
        self,
        url: str,
        title: str,
        target_price_eur: float,
        condition: str = "any",
        channels: list[str] | None = None,
        cooldown_minutes: int = 60,
    ) -> None:
        """Upsert a price alert rule for *url*."""
        import json

        self.db.table("alert_rules").insert(
            {
                "url": url,
                "title": title,
                "target_price_eur": float(target_price_eur),
                "condition": condition,
                "channels": json.dumps(channels or [], ensure_ascii=False),
                "cooldown_minutes": int(cooldown_minutes),
                "added_at": utcnow_iso(),
                "last_triggered": None,
                "is_active": 1,
            },
            pk="url",
            replace=True,
        )

    def get_price_alert_rule(self, url: str) -> dict | None:
        """Return a single alert rule by URL, or None."""
        import json

        rows = list(
            self.db["alert_rules"].rows_where("url = ?", [url])
        )
        if not rows:
            return None
        row = rows[0]
        return {
            "url": row["url"],
            "title": row["title"],
            "target_price_eur": row["target_price_eur"],
            "condition": row["condition"],
            "channels": json.loads(row["channels"]),
            "cooldown_minutes": row["cooldown_minutes"],
            "added_at": row["added_at"],
            "last_triggered": row["last_triggered"],
            "is_active": bool(row["is_active"]),
        }

    def list_price_alert_rules(self, active_only: bool = False) -> list[dict]:
        """List all alert rules, optionally only active ones."""
        import json

        if active_only:
            rows = list(
                self.db["alert_rules"].rows_where("is_active = 1")
            )
        else:
            rows = list(
                self.db["alert_rules"].rows_where("1")
            )
        return [
            {
                "url": row["url"],
                "title": row["title"],
                "target_price_eur": row["target_price_eur"],
                "condition": row["condition"],
                "channels": json.loads(row["channels"]),
                "cooldown_minutes": row["cooldown_minutes"],
                "added_at": row["added_at"],
                "last_triggered": row["last_triggered"],
                "is_active": bool(row["is_active"]),
            }
            for row in rows
        ]

    def remove_price_alert_rule(self, url: str) -> bool:
        """Remove an alert rule by URL. Returns True if a row was deleted."""
        rows = list(
            self.db["alert_rules"].rows_where("url = ?", [url])
        )
        if not rows:
            return False
        self.db.table("alert_rules").delete(url)
        return True

    def set_rule_active(self, url: str, active: bool) -> bool:
        """Activate or deactivate an alert rule. Returns True if a row existed."""
        rows = list(
            self.db["alert_rules"].rows_where("url = ?", [url])
        )
        if not rows:
            return False
        self.db.table("alert_rules").update(
            url, {"is_active": 1 if active else 0}
        )
        return True

    def set_rule_last_triggered(self, url: str, timestamp: str) -> None:
        """Record when a rule last fired (for cooldown enforcement)."""
        self.db.execute(
            "UPDATE alert_rules SET last_triggered = ? WHERE url = ?",
            (timestamp, url),
        )
