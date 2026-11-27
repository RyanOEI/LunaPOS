"""Asynchronous PostgreSQL asyncpg Client Helper for LunaPOS Concurrency & Race Condition Testing."""

import asyncpg
from typing import Optional


class AsyncDBClient:
    """Helper wrapping asyncpg pool for asynchronous concurrency and lock testing."""

    def __init__(self, host="127.0.0.1", port=5432, user="LunaPOS", password="051120", dbname="lunapos_e2e_test", min_size=5, max_size=20):
        self.dsn = f"postgresql://{user}:{password}@{host}:{port}/{dbname}"
        self.min_size = min_size
        self.max_size = max_size
        self._pool: Optional[asyncpg.Pool] = None

    async def init_pool(self):
        if self._pool is None:
            self._pool = await asyncpg.create_pool(
                dsn=self.dsn,
                min_size=self.min_size,
                max_size=self.max_size,
            )
        return self._pool

    async def close_pool(self):
        if self._pool:
            await self._pool.close()
            self._pool = None

    @property
    def pool(self) -> asyncpg.Pool:
        if self._pool is None:
            raise RuntimeError("Pool is not initialized. Call await client.init_pool() first.")
        return self._pool

    async def execute(self, query: str, *args):
        async with self.pool.acquire() as conn:
            return await conn.execute(query, *args)

    async def fetch_one(self, query: str, *args):
        async with self.pool.acquire() as conn:
            row = await conn.fetchrow(query, *args)
            return dict(row) if row else None

    async def fetch_all(self, query: str, *args):
        async with self.pool.acquire() as conn:
            rows = await conn.fetch(query, *args)
            return [dict(r) for r in rows]

    async def run_in_transaction(self, callback):
        """Executes an async callback(conn) inside a database transaction."""
        async with self.pool.acquire() as conn:
            async with conn.transaction():
                return await callback(conn)
