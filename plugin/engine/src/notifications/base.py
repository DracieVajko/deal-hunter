"""Notification base types."""

import logging
from abc import ABC, abstractmethod
from dataclasses import dataclass, field
from datetime import datetime, timedelta

logger = logging.getLogger(__name__)


@dataclass
class Alert:
    """Alert to be sent through notification channels."""
    title: str
    message: str
    severity: str = "info"
    source: str = "auto-deal-searcher"
    timestamp: str = ""
    metadata: dict = field(default_factory=dict)

    def __post_init__(self):
        if not self.timestamp:
            self.timestamp = datetime.now().isoformat()


class NotificationChannel(ABC):
    """Abstract base class for notification channels."""

    def __init__(self, name: str, cooldown_minutes: int = 60):
        self.name = name
        self.cooldown_minutes = cooldown_minutes
        self._last_sent: dict[str, datetime] = {}

    @abstractmethod
    async def send(self, alert: Alert) -> bool:
        """Send alert through this channel. Returns True if sent successfully."""
        pass

    @property
    def cooldown_seconds(self) -> int:
        """Cooldown expressed in seconds, matching NotificationManager."""
        return int(self.cooldown_minutes * 60)

    def check_cooldown(self, alert_key: str) -> bool:
        """Public cooldown gate: True when *alert_key* may be sent now."""
        if alert_key not in self._last_sent:
            return True
        elapsed = datetime.now() - self._last_sent[alert_key]
        return elapsed >= timedelta(seconds=self.cooldown_seconds)

    def record_sent(self, alert_key: str) -> None:
        """Record that *alert_key* was delivered now."""
        self._last_sent[alert_key] = datetime.now()

    # Backwards-compatible protected aliases.
    _check_cooldown = check_cooldown
    _record_sent = record_sent
