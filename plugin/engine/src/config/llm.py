"""LLM provider and local-coordination configuration models."""

from __future__ import annotations

from typing import Literal

from pydantic import BaseModel


class LLMLocalConfig(BaseModel):
    type: Literal["lmstudio", "ollama", "llamacpp"]
    endpoint: str
    model: str = "auto"


class LLMAPIConfig(BaseModel):
    provider: Literal["openrouter", "gemini", "mistral"]
    api_key_env: str
    model: str


class LocalCoordinationConfig(BaseModel):
    enabled: bool = True
    policy: Literal["wait", "cloud", "never", "force"] = "wait"
    quiet_seconds: int = 300
    poll_seconds: int = 15
    max_wait_seconds: int = 0
    probe_busy: bool = False
    # Maximum number of models that may be loaded simultaneously (including
    # ours). Default 1: if another model is already resident we wait.
    max_concurrent_models: int = 1
    # How long (seconds) to wait for a slot before falling back to cloud.
    # Default 3600 (1 hour).
    wait_timeout_seconds: int = 3600
    # Poll interval (seconds) while waiting for a slot.
    wait_poll_seconds: int = 120
    # Preload the model at startup so the first request is fast.
    preload: bool = False
    # Unload the model after the job finishes to free resources.
    unload_after_job: bool = True


class LLMConfig(BaseModel):
    local: list[LLMLocalConfig] = []
    api_fallback: list[LLMAPIConfig] = []
    # LLM optimization settings
    reasoning_enabled: bool = True
    reasoning_effort: Literal["low", "medium", "high"] = "medium"
    reasoning_token_budget: int = 4096  # Max tokens for reasoning
    context_window: int = 32768  # Max context window (model dependent)
    auto_context_sizing: bool = True
    total_token_budget: int = 128000
    local_coordination: LocalCoordinationConfig | None = None


LLMConfig.model_rebuild()
LLMLocalConfig.model_rebuild()
LLMAPIConfig.model_rebuild()
LocalCoordinationConfig.model_rebuild()
