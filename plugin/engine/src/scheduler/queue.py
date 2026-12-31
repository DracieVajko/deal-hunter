"""Serial run queue for the system monitor.

Jobs submitted while another is running wait in an ``asyncio.Queue`` in FIFO
order. A single SchedulerService worker drains the queue, so at most one job
runs at a time.
"""

from __future__ import annotations

import asyncio

from src.scheduler.plan import ScheduledJob


class RunQueue:
    """FIFO queue of jobs drained by one worker.

    ``submit`` enqueues a job. ``next_job`` blocks until a job is available
    and marks the queue as running; ``done`` clears that flag. Actual mutual
    exclusion comes from the single consumer draining the queue.
    """

    def __init__(self) -> None:
        self._queue: asyncio.Queue[ScheduledJob] = asyncio.Queue()
        self._lock = asyncio.Lock()
        self._running = False

    @property
    def is_running(self) -> bool:
        """True while a job is currently being executed."""
        return self._running

    @property
    def waitlist_size(self) -> int:
        """Number of jobs waiting to run (queued but not started)."""
        return self._queue.qsize()

    async def submit(self, job: ScheduledJob) -> None:
        """Enqueue *job* for serial execution."""
        await self._queue.put(job)

    async def next_job(self) -> ScheduledJob:
        """Block until the next job is available and mark the queue running."""
        job = await self._queue.get()
        async with self._lock:
            self._running = True
        return job

    async def done(self) -> None:
        """Mark the current job finished and release the run lock."""
        async with self._lock:
            self._running = False
