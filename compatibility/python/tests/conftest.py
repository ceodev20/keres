"""Shared helpers for the keres-playwright test suite."""

from __future__ import annotations

import asyncio


def run(coro):
    """Runs an async test scenario to completion."""
    return asyncio.run(coro)
