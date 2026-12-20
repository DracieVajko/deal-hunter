"""Typing contract for the class that composes the storage store mixins.

The stores are mixins: each one uses ``self.db`` and, occasionally, a method
another store defines. Neither exists on the mixin itself, so without a declared
host contract mypy reports every use as ``attr-defined`` on the mixin.

Each mixin therefore inherits its host protocol at type-check time only::

    if TYPE_CHECKING:
        from src.storage.stores.host import DealStoreHost as _Host
    else:
        _Host = object

    class DealStoreMixin(_Host):
        ...

:class:`~src.storage.manager.StorageManager` is the real host and provides
every member declared here; mypy checks the mixins against the protocol and the
runtime class hierarchy stays exactly as it was (``_Host`` is ``object`` at
runtime).
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Protocol

from src.domain.deal import Deal
from src.storage.records import StoredDeal

if TYPE_CHECKING:
    from src.storage.schema import Database


class DatabaseHost(Protocol):
    """A host that owns the shared SQLite connection."""

    db: Database


class DealStoreHost(DatabaseHost, Protocol):
    """What :class:`~src.storage.stores.deal_store.DealStoreMixin` may call."""

    def get_deal_by_url(self, url: str) -> StoredDeal | None:
        return None

    def _upsert_deal(self, deal: Deal) -> int:
        return 0

    # Implemented by PriceHistoryStoreMixin. The body is concrete on purpose:
    # mypy treats a bare ``...`` or ``raise NotImplementedError`` as abstract and
    # then calls StorageManager abstract, though the real method sits later in
    # the MRO.
    def _insert_price_sighting(
        self, deal: Deal, run_id: str, deal_id: int
    ) -> int | None:
        return None


class PriceHistoryHost(DatabaseHost, Protocol):
    """What :class:`~src.storage.stores.price_history_store.PriceHistoryStoreMixin` may call."""

    def _upsert_deal(self, deal: Deal) -> int:
        return 0

    def _insert_price_sighting(
        self, deal: Deal, run_id: str, deal_id: int
    ) -> int | None:
        return None


__all__ = ["DatabaseHost", "DealStoreHost", "PriceHistoryHost"]
