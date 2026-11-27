"""Root conftest.py for LunaPOS E2E Test Suite.

Provisions isolated PostgreSQL database lunapos_e2e_test,
applies the full 30-table schema, 3 views, extensions, and idempotent seeding.
Provides test_db, db_client, and async_db_pool fixtures.
"""

import pytest
import pytest_asyncio
import psycopg2
import asyncpg
from typing import AsyncGenerator, Generator

from helpers.ddl_loader import (
    provision_database,
    apply_schema,
    apply_seeds,
    truncate_transactional_tables,
    reset_all_user_data,
)
from helpers.db_client import DBClient
from helpers.async_db import AsyncDBClient

DB_HOST = "127.0.0.1"
DB_PORT = 5432
DB_USER = "LunaPOS"
DB_PASS = "051120"
TEST_DB_NAME = "lunapos_e2e_test"
TEST_DSN = f"postgresql://{DB_USER}:{DB_PASS}@{DB_HOST}:{DB_PORT}/{TEST_DB_NAME}"


@pytest.fixture(scope="session")
def setup_test_database():
    """Session-scoped fixture: provisions test DB, applies full DDL schema and seeds."""
    provision_database(
        host=DB_HOST,
        port=DB_PORT,
        user=DB_USER,
        password=DB_PASS,
        dbname=TEST_DB_NAME,
    )
    conn = psycopg2.connect(
        host=DB_HOST,
        port=DB_PORT,
        user=DB_USER,
        password=DB_PASS,
        dbname=TEST_DB_NAME,
    )
    apply_schema(conn)
    apply_seeds(conn)
    conn.close()
    yield TEST_DB_NAME


@pytest.fixture(scope="function")
def test_db(setup_test_database) -> Generator[DBClient, None, None]:
    """Function-scoped fixture providing a DBClient instance with clean table isolation."""
    client = DBClient(
        host=DB_HOST,
        port=DB_PORT,
        user=DB_USER,
        password=DB_PASS,
        dbname=TEST_DB_NAME,
    )
    # Ensure tables are clean before running test
    truncate_transactional_tables(client.raw_connection)
    yield client
    # Clean up after test
    try:
        truncate_transactional_tables(client.raw_connection)
    except Exception:
        pass
    client.close()


@pytest.fixture(scope="function")
def master_db(setup_test_database) -> Generator[DBClient, None, None]:
    """Function-scoped fixture that resets all user & master data to pristine seed state."""
    client = DBClient(
        host=DB_HOST,
        port=DB_PORT,
        user=DB_USER,
        password=DB_PASS,
        dbname=TEST_DB_NAME,
    )
    reset_all_user_data(client.raw_connection)
    yield client
    reset_all_user_data(client.raw_connection)
    client.close()


@pytest_asyncio.fixture(scope="function")
async def async_db_pool(setup_test_database) -> AsyncGenerator[AsyncDBClient, None]:
    """Function-scoped asyncpg pool fixture for concurrency and async testing."""
    client = AsyncDBClient(
        host=DB_HOST,
        port=DB_PORT,
        user=DB_USER,
        password=DB_PASS,
        dbname=TEST_DB_NAME,
        min_size=2,
        max_size=15,
    )
    await client.init_pool()
    yield client
    await client.close_pool()
