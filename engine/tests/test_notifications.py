import pytest

from src.notifications.manager import NotificationManager


@pytest.mark.asyncio
async def test_cooldown_dedups():
    mgr = NotificationManager(cooldown_seconds=3600)
    assert await mgr.should_notify("hi") is True
    assert await mgr.should_notify("hi") is False


def test_channel_public_cooldown_api():
    from src.notifications.base import Alert, NotificationChannel

    class DummyChannel(NotificationChannel):
        async def send(self, alert: Alert) -> bool:
            return True

    channel = DummyChannel("dummy", cooldown_minutes=60)
    assert channel.cooldown_seconds == 3600
    assert channel.check_cooldown("key") is True
    channel.record_sent("key")
    assert channel.check_cooldown("key") is False
