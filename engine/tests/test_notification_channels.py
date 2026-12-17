"""Direct tests for the email and Discord notification channels."""

from __future__ import annotations

import pytest

from src.notifications.base import Alert
from src.notifications.channels.discord import DiscordChannel
from src.notifications.channels.email import EmailChannel


def _alert() -> Alert:
    return Alert(
        title="Price drop",
        message="Laptop dropped to 450 EUR",
        severity="warning",
        metadata={"url": "https://example.test/1"},
    )


@pytest.mark.asyncio
async def test_email_channel_unconfigured_returns_false(monkeypatch):
    for var in (
        "ADS_EMAIL_SMTP_HOST",
        "ADS_EMAIL_TO",
        "ADS_EMAIL_FROM",
        "ADS_EMAIL_USER",
    ):
        monkeypatch.delenv(var, raising=False)
    assert await EmailChannel().send(_alert()) is False


@pytest.mark.asyncio
async def test_email_channel_success_sends_smtp_message(monkeypatch):
    monkeypatch.setenv("ADS_EMAIL_SMTP_HOST", "smtp.example.test")
    monkeypatch.setenv("ADS_EMAIL_SMTP_PORT", "2525")
    monkeypatch.setenv("ADS_EMAIL_TO", "to@example.test")
    monkeypatch.setenv("ADS_EMAIL_FROM", "from@example.test")
    monkeypatch.setenv("ADS_EMAIL_USER", "user@example.test")
    monkeypatch.setenv("ADS_EMAIL_PASSWORD", "secret")

    events = []

    class FakeSMTP:
        def __init__(self, host, port, timeout=None):
            events.append(("connect", host, port, timeout))

        def __enter__(self):
            return self

        def __exit__(self, *exc):
            return False

        def starttls(self):
            events.append(("starttls",))

        def login(self, user, password):
            events.append(("login", user, password))

        def send_message(self, msg):
            events.append(("send", msg["Subject"], msg["To"], msg.get_content()))

    monkeypatch.setattr("src.notifications.channels.email.smtplib.SMTP", FakeSMTP)
    assert await EmailChannel().send(_alert()) is True
    assert ("connect", "smtp.example.test", 2525, 30) in events
    assert ("starttls",) in events
    assert ("login", "user@example.test", "secret") in events
    send = next(e for e in events if e[0] == "send")
    assert "[AutoDealSearcher] Price drop" == send[1]
    assert "Laptop dropped to 450 EUR" in send[3]


@pytest.mark.asyncio
async def test_email_channel_smtp_failure_returns_false(monkeypatch):
    monkeypatch.setenv("ADS_EMAIL_SMTP_HOST", "smtp.example.test")
    monkeypatch.setenv("ADS_EMAIL_TO", "to@example.test")
    monkeypatch.setenv("ADS_EMAIL_FROM", "from@example.test")

    class FailingSMTP:
        def __init__(self, *args, **kwargs):
            raise OSError("connection refused")

    monkeypatch.setattr("src.notifications.channels.email.smtplib.SMTP", FailingSMTP)
    assert await EmailChannel().send(_alert()) is False


class _FakeResponse:
    def __init__(self, status=204):
        self.status = status

    async def __aenter__(self):
        return self

    async def __aexit__(self, *exc):
        return False


class _FakeSession:
    def __init__(self, response=None, exc=None):
        self.response = response
        self.exc = exc
        self.posted = None

    async def __aenter__(self):
        return self

    async def __aexit__(self, *exc):
        return False

    def post(self, url, **kwargs):
        self.posted = (url, kwargs)
        if self.exc:
            raise self.exc
        return self.response


@pytest.mark.asyncio
async def test_discord_channel_success_posts_embed(monkeypatch):
    session = _FakeSession(_FakeResponse(204))
    monkeypatch.setattr(
        "src.notifications.channels.discord.aiohttp.ClientSession", lambda: session
    )
    channel = DiscordChannel("discord", "https://discord.test/webhook")
    assert await channel.send(_alert()) is True
    url, kwargs = session.posted
    assert url == "https://discord.test/webhook"
    embed = kwargs["json"]["embeds"][0]
    assert embed["title"] == "Price drop"
    assert embed["color"] == 0xF39C12
    assert any(f["name"] == "url" for f in embed["fields"])


@pytest.mark.asyncio
async def test_discord_channel_non_2xx_returns_false(monkeypatch):
    session = _FakeSession(_FakeResponse(500))
    monkeypatch.setattr(
        "src.notifications.channels.discord.aiohttp.ClientSession", lambda: session
    )
    assert await DiscordChannel("discord", "https://discord.test/webhook").send(_alert()) is False


@pytest.mark.asyncio
async def test_discord_channel_exception_returns_false(monkeypatch):
    session = _FakeSession(exc=RuntimeError("network down"))
    monkeypatch.setattr(
        "src.notifications.channels.discord.aiohttp.ClientSession", lambda: session
    )
    assert await DiscordChannel("discord", "https://discord.test/webhook").send(_alert()) is False
