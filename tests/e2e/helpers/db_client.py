"""Synchronous PostgreSQL DB Client Helper for LunaPOS E2E Testing."""

import psycopg2
import psycopg2.extras
from contextlib import contextmanager
from decimal import Decimal


class DBClient:
    """Helper class wrapping psycopg2 connection for synchronous test operations."""

    def __init__(self, host="127.0.0.1", port=5432, user="LunaPOS", password="051120", dbname="lunapos_e2e_test"):
        self.host = host
        self.port = port
        self.user = user
        self.password = password
        self.dbname = dbname
        self._conn = None

    def connect(self):
        if self._conn is None or self._conn.closed:
            self._conn = psycopg2.connect(
                host=self.host,
                port=self.port,
                user=self.user,
                password=self.password,
                dbname=self.dbname,
                cursor_factory=psycopg2.extras.RealDictCursor,
            )
            self._conn.autocommit = False
        return self._conn

    @property
    def raw_connection(self):
        return self.connect()

    def close(self):
        if self._conn and not self._conn.closed:
            self._conn.close()
            self._conn = None

    @contextmanager
    def transaction(self):
        """Context manager for atomic transaction block."""
        conn = self.connect()
        try:
            with conn.cursor() as cur:
                yield cur
            conn.commit()
        except Exception:
            conn.rollback()
            raise

    def execute(self, query, params=None):
        with self.transaction() as cur:
            cur.execute(query, params or ())
            return cur.rowcount

    def fetch_one(self, query, params=None):
        conn = self.connect()
        try:
            with conn.cursor() as cur:
                cur.execute(query, params or ())
                res = cur.fetchone()
                conn.commit()
                return dict(res) if res is not None else None
        except Exception:
            conn.rollback()
            raise

    def fetch_all(self, query, params=None):
        conn = self.connect()
        try:
            with conn.cursor() as cur:
                cur.execute(query, params or ())
                rows = cur.fetchall()
                conn.commit()
                return [dict(r) for r in rows]
        except Exception:
            conn.rollback()
            raise

    def table_exists(self, table_name, schema="public"):
        row = self.fetch_one(
            """
            SELECT 1 FROM information_schema.tables 
            WHERE table_schema = %s AND table_name = %s
            """,
            (schema, table_name),
        )
        return row is not None

    def view_exists(self, view_name, schema="public"):
        row = self.fetch_one(
            """
            SELECT 1 FROM information_schema.views 
            WHERE table_schema = %s AND table_name = %s
            """,
            (schema, view_name),
        )
        return row is not None

    def count(self, table_name, condition=None, params=None):
        sql = f"SELECT COUNT(*) AS cnt FROM {table_name}"
        if condition:
            sql += f" WHERE {condition}"
        row = self.fetch_one(sql, params)
        return row["cnt"] if row else 0

    def get_column_data_type(self, table_name, column_name):
        row = self.fetch_one(
            """
            SELECT data_type, numeric_precision, numeric_scale 
            FROM information_schema.columns 
            WHERE table_name = %s AND column_name = %s
            """,
            (table_name, column_name),
        )
        return row
