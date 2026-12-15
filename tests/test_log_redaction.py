"""Credentials in URLs must never reach the logs."""

from src.llm.client import redact_url


def test_gemini_key_is_redacted():
    url = "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent?key=AIzaSyFAKEKEY"
    redacted = redact_url(url)
    assert "AIzaSyFAKEKEY" not in redacted
    assert "key=<redacted>" in redacted
    assert redacted.startswith("https://generativelanguage.googleapis.com/")


def test_other_secret_query_params_are_redacted():
    for param in ("api_key", "token", "access_token", "secret"):
        redacted = redact_url(f"https://example.test/v1?{param}=supersecret&page=2")
        assert "supersecret" not in redacted
        assert f"{param}=<redacted>" in redacted
        assert "page=2" in redacted


def test_clean_url_is_unchanged():
    url = "https://example.test/search?q=rtx+3060&page=1"
    assert redact_url(url) == url
