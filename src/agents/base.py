"""Agent base classes."""

from __future__ import annotations

import logging
from abc import ABC, abstractmethod
from dataclasses import dataclass, field
from datetime import datetime, timezone
from enum import Enum
from typing import Generic, Optional, TypeVar

logger = logging.getLogger(__name__)

T = TypeVar("T")
R = TypeVar("R")


class AgentRole(str, Enum):
    """Agent roles in the Diamond Search methodology."""
    QUERY_EXPANSION = "query_expansion"
    SITE_SELECTION = "site_selection"
    MARKET_INTEL = "market_intel"
    DOMAIN_EXPERT = "domain_expert"
    LATEST_TECH = "latest_tech"
    PRICE_HUNTER = "price_hunter"
    RECOMMENDATION = "recommendation"
    COORDINATOR = "coordinator"


class AgentStatus(str, Enum):
    """Agent lifecycle status."""
    IDLE = "idle"
    RUNNING = "running"
    COMPLETED = "completed"
    FAILED = "failed"


@dataclass
class AgentResult(Generic[R]):
    """Result from agent execution."""
    agent_name: str
    success: bool
    payload: Optional[R] = None
    error: Optional[str] = None
    started_at: datetime = field(default_factory=lambda: datetime.now(timezone.utc))
    completed_at: Optional[datetime] = None
    metadata: dict = field(default_factory=dict)


class AgentBase(ABC, Generic[T, R]):
    """Base class for all agents in the Diamond Search pipeline."""

    def __init__(self, name: str, role: AgentRole, config: dict | None = None):
        self.name = name
        self.role = role
        self.config = config or {}
        self.status = AgentStatus.IDLE
        self._running = False

    @property
    def is_running(self) -> bool:
        return self._running

    @abstractmethod
    async def execute(self, input_data: T) -> AgentResult[R]:
        """Execute the agent's main logic."""
        pass

    async def run(self, input_data: T) -> AgentResult[R]:
        """Execute the agent with error handling and timing."""
        self.status = AgentStatus.RUNNING
        self._running = True
        try:
            result = await self.execute(input_data)
            result.completed_at = datetime.now(timezone.utc)
            self.status = AgentStatus.COMPLETED if result.success else AgentStatus.FAILED
            return result
        except Exception as e:
            logger.exception(f"Agent {self.name} failed")
            self.status = AgentStatus.FAILED
            return AgentResult(
                agent_name=self.name,
                success=False,
                error=str(e),
                completed_at=datetime.now(timezone.utc),
            )
        finally:
            self._running = False
