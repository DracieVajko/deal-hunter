"""SQLite storage manager composed from focused stores."""

from __future__ import annotations

from pathlib import Path

from src.storage.records import PriceHistoryEntry, RunRecord, StoredDeal, _row_to_stored_deal
from src.storage.stores.alert_rule_store import AlertRuleStoreMixin
from src.storage.stores.deal_store import DealStoreMixin
from src.storage.stores.price_history_store import PriceHistoryStoreMixin
from src.storage.stores.run_store import RunStoreMixin
from src.storage.stores.schedule_store import ScheduleStoreMixin
from src.storage.stores.specs_store import SpecsStoreMixin
from src.storage.schema import get_db

__all__ = [
    "PriceHistoryEntry",
    "RunRecord",
    "StorageManager",
    "StoredDeal",
]


class StorageManager(
    DealStoreMixin,
    PriceHistoryStoreMixin,
    RunStoreMixin,
    SpecsStoreMixin,
    AlertRuleStoreMixin,
    ScheduleStoreMixin,
):
    """Facade over focused SQLite stores sharing one schema connection."""

    def __init__(self, db_path: str):
        self.db_path = Path(db_path)
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self.db = get_db(db_path)
