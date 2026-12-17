"""Resolve CLI config through src.cli.app so runtime overlays stay effective."""

from __future__ import annotations


def _load_config(*args, **kwargs):
    import importlib

    app_module = importlib.import_module("src.cli.app")
    return app_module._load_config(*args, **kwargs)
