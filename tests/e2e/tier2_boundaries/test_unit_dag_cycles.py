"""Tier 2: Boundary & Corner Cases Suite - Chained Unit Conversion DAG Resolver.

Coverage:
- T2-BD-11: 2-node cycle detection (A -> B -> A)
- T2-BD-12: 3-node cycle detection (A -> B -> C -> A)
- T2-BD-13: Disconnected DAG rejection (nodes not reaching base unit)
- T2-BD-14: Self-loop rejection on non-base units in database check constraint and resolver
- Transitive & deep chained conversion graphs (5+ tiers) with exact factor_to_base computation
- Deep cycle detection at terminal nodes
- Multiple branches resolving to same base unit (diamond / tree structure)
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid

from helpers.db_client import DBClient
from helpers.unit_resolver_helper import UnitResolverHelper, UnitConversionNode


def test_t2_bd_11_dag_cycle_2_node_detected():
    """T2-BD-11: 2-node cyclic conversion (A -> B -> A) is rejected by unit resolver."""
    u_base = "unit_pcs"
    u_pack = "unit_pack"

    resolver = UnitResolverHelper(base_unit_id=u_base)
    # Base unit: Pcs -> Pcs = 1
    resolver.add_conversion(from_unit_id=u_base, to_unit_id=u_base, conversion_factor=Decimal("1.0000"), is_base_unit=True)

    # 2-node cycle: Pack -> Box, Box -> Pack
    u_box = "unit_box"
    resolver.add_conversion(from_unit_id=u_pack, to_unit_id=u_box, conversion_factor=Decimal("5.0000"))
    resolver.add_conversion(from_unit_id=u_box, to_unit_id=u_pack, conversion_factor=Decimal("2.0000"))

    with pytest.raises(ValueError) as excinfo:
        resolver.resolve_all()

    assert "Circular unit conversion loop detected" in str(excinfo.value)
    assert u_pack in str(excinfo.value)
    assert u_box in str(excinfo.value)


def test_t2_bd_12_dag_cycle_3_node_detected():
    """T2-BD-12: 3-node cyclic conversion (Box -> Pack -> Carton -> Box) is rejected."""
    u_base = "unit_pcs"
    resolver = UnitResolverHelper(base_unit_id=u_base)
    resolver.add_conversion(from_unit_id=u_base, to_unit_id=u_base, conversion_factor=Decimal("1.0000"), is_base_unit=True)

    u_box = "unit_box"
    u_pack = "unit_pack"
    u_carton = "unit_carton"

    resolver.add_conversion(from_unit_id=u_box, to_unit_id=u_pack, conversion_factor=Decimal("10.0000"))
    resolver.add_conversion(from_unit_id=u_pack, to_unit_id=u_carton, conversion_factor=Decimal("4.0000"))
    resolver.add_conversion(from_unit_id=u_carton, to_unit_id=u_box, conversion_factor=Decimal("2.0000"))

    with pytest.raises(ValueError) as excinfo:
        resolver.resolve_all()

    assert "Circular unit conversion loop detected" in str(excinfo.value)


def test_t2_bd_13_dag_disconnected_rejected():
    """T2-BD-13: Disconnected unit hierarchy not reaching base unit is rejected."""
    u_base = "unit_pcs"
    resolver = UnitResolverHelper(base_unit_id=u_base)
    resolver.add_conversion(from_unit_id=u_base, to_unit_id=u_base, conversion_factor=Decimal("1.0000"), is_base_unit=True)

    # "Meter" -> "Roll", but neither points to "Pcs"
    u_meter = "unit_meter"
    u_roll = "unit_roll"
    resolver.add_conversion(from_unit_id=u_meter, to_unit_id=u_roll, conversion_factor=Decimal("100.0000"))

    with pytest.raises(ValueError) as excinfo:
        resolver.resolve_all()

    assert "disconnected" in str(excinfo.value).lower() or "missing" in str(excinfo.value).lower()


def test_t2_bd_14_dag_self_loop_db_constraint(test_db: DBClient):
    """T2-BD-14: Database check constraint rejects self-loop on non-base unit."""
    cid = str(uuid.uuid4())
    uid_pcs = str(uuid.uuid4())
    uid_pack = str(uuid.uuid4())
    pid = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'DAG Cat')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pieces', 'Pcs-T2', 'COUNT')", (uid_pcs,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pack', 'Pk-T2', 'COUNT')", (uid_pack,))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id)
        VALUES (%s, 'SKU-T2-DAG', 'DAG Product', %s, %s, 10, %s, 20, %s)
    """, (pid, cid, uid_pcs, uid_pcs, uid_pcs))

    # Base unit: is_base_unit = TRUE, from = to, factor = 1 -> OK
    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES (%s, %s, %s, 1.0000, 1.0000, 1000.00, TRUE)
    """, (pid, uid_pcs, uid_pcs))

    # Self-loop on non-base unit: is_base_unit = FALSE, from = to -> MUST FAIL DB CHECK
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
            VALUES (%s, %s, %s, 2.0000, 2.0000, 2000.00, FALSE)
        """, (pid, uid_pack, uid_pack))


def test_t2_bd_dag_deep_5_tier_chained_graph():
    """Deep chained graph traversal (5 tiers: Pcs -> Pack -> Dus -> Karton -> Pallet)."""
    resolver = UnitResolverHelper(base_unit_id="Pcs")
    resolver.add_conversion(from_unit_id="Pcs", to_unit_id="Pcs", conversion_factor=Decimal("1.0000"), is_base_unit=True)
    resolver.add_conversion(from_unit_id="Pack", to_unit_id="Pcs", conversion_factor=Decimal("10.0000"))
    resolver.add_conversion(from_unit_id="Dus", to_unit_id="Pack", conversion_factor=Decimal("12.0000"))
    resolver.add_conversion(from_unit_id="Karton", to_unit_id="Dus", conversion_factor=Decimal("5.0000"))
    resolver.add_conversion(from_unit_id="Pallet", to_unit_id="Karton", conversion_factor=Decimal("4.0000"))

    factors = resolver.resolve_all()
    # Pcs = 1
    # Pack = 10
    # Dus = 12 * 10 = 120
    # Karton = 5 * 120 = 600
    # Pallet = 4 * 600 = 2400
    assert factors["Pcs"] == Decimal("1.0000")
    assert factors["Pack"] == Decimal("10.0000")
    assert factors["Dus"] == Decimal("120.0000")
    assert factors["Karton"] == Decimal("600.0000")
    assert factors["Pallet"] == Decimal("2400.0000")


def test_t2_bd_dag_deep_cycle_at_terminal_node():
    """Deep chained graph with cycle back from terminal node to intermediate node."""
    resolver = UnitResolverHelper(base_unit_id="Pcs")
    resolver.add_conversion(from_unit_id="Pcs", to_unit_id="Pcs", conversion_factor=Decimal("1.0000"), is_base_unit=True)
    resolver.add_conversion(from_unit_id="Pack", to_unit_id="Pcs", conversion_factor=Decimal("10.0000"))
    resolver.add_conversion(from_unit_id="Dus", to_unit_id="Pack", conversion_factor=Decimal("12.0000"))
    resolver.add_conversion(from_unit_id="Karton", to_unit_id="Dus", conversion_factor=Decimal("5.0000"))
    resolver.add_conversion(from_unit_id="Pallet", to_unit_id="Karton", conversion_factor=Decimal("4.0000"))
    # Introduce cycle: Karton points to Pallet instead of Dus
    resolver.add_conversion(from_unit_id="Karton", to_unit_id="Pallet", conversion_factor=Decimal("5.0000"))

    with pytest.raises(ValueError) as excinfo:
        resolver.resolve_all()

    assert "Circular unit conversion loop detected" in str(excinfo.value)


def test_t2_bd_dag_multiple_branches_tree_resolution():
    """Multiple independent branches converging towards base unit (tree hierarchy)."""
    resolver = UnitResolverHelper(base_unit_id="Pcs")
    resolver.add_conversion(from_unit_id="Pcs", to_unit_id="Pcs", conversion_factor=Decimal("1.0000"), is_base_unit=True)
    # Branch 1: Pack -> Dus -> Base
    resolver.add_conversion(from_unit_id="Dus", to_unit_id="Pcs", conversion_factor=Decimal("24.0000"))
    resolver.add_conversion(from_unit_id="HalfDus", to_unit_id="Dus", conversion_factor=Decimal("0.5000"))
    # Branch 2: InnerPack -> Base
    resolver.add_conversion(from_unit_id="InnerPack", to_unit_id="Pcs", conversion_factor=Decimal("6.0000"))

    factors = resolver.resolve_all()
    assert factors["Pcs"] == Decimal("1.0000")
    assert factors["Dus"] == Decimal("24.0000")
    assert factors["HalfDus"] == Decimal("12.0000")
    assert factors["InnerPack"] == Decimal("6.0000")


def test_t2_bd_dag_zero_and_negative_conversion_rejected():
    """Conversion factor <= 0 must be rejected immediately."""
    resolver = UnitResolverHelper(base_unit_id="Pcs")
    with pytest.raises(ValueError):
        resolver.add_conversion(from_unit_id="Pack", to_unit_id="Pcs", conversion_factor=Decimal("0.0000"))

    with pytest.raises(ValueError):
        resolver.add_conversion(from_unit_id="Pack", to_unit_id="Pcs", conversion_factor=Decimal("-5.0000"))
