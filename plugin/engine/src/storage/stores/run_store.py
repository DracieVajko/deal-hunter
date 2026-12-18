"""Persistence store mixin: run_store."""

from __future__ import annotations

from src.storage.records import RunRecord
from src.utils.time import utcnow_iso


from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from src.storage.stores.host import DatabaseHost as _Host
else:
    _Host = object


class RunStoreMixin(_Host):
    def create_run(self, run_id: str, prompt: str, condition: str, category: str) -> None:
        self.db["runs"].insert({
            "id": run_id,
            "prompt": prompt,
            "condition": condition,
            "category": category,
            "started_at": utcnow_iso(),
            "completed_at": None,
            "total_deals": 0,
            "new_deals": 0,
            "status": "running",
        }, pk="id")

    def complete_run(self, run_id: str, total_deals: int, new_deals: int, status: str = "completed", error: str = "") -> None:
        self.db["runs"].update(run_id, {
            "completed_at": utcnow_iso(),
            "total_deals": total_deals,
            "new_deals": new_deals,
            "status": status,
            "error_message": error,
        })

    def get_last_completed_run(self) -> RunRecord | None:
        row = self.db.execute("""
            SELECT * FROM runs 
            WHERE status = 'completed' 
            ORDER BY completed_at DESC LIMIT 1
        """).fetchone()
        return RunRecord(**row) if row else None

    def get_run(self, run_id: str) -> RunRecord | None:
        row = self.db["runs"].get(run_id)
        return RunRecord(**row) if row else None

    def get_all_runs(self, limit: int = 50) -> list[RunRecord]:
        rows = self.db["runs"].rows_where(order_by="started_at DESC", limit=limit)
        return [RunRecord(**row) for row in rows]

    def add_alert(self, run_id: str, rule_name: str, message: str, severity: str = "info") -> int:
        result = self.db["alerts"].insert({
            "run_id": run_id,
            "rule_name": rule_name,
            "message": message,
            "severity": severity,
            "sent": 0,
        })
        assert result.last_pk is not None
        return int(result.last_pk)

    def get_unsent_alerts(self) -> list[dict]:
        return [dict(r) for r in self.db["alerts"].rows_where("sent = 0", order_by="created_at")]

    def mark_alert_sent(self, alert_id: int) -> None:
        self.db["alerts"].update(alert_id, {"sent": 1, "sent_at": utcnow_iso()})
