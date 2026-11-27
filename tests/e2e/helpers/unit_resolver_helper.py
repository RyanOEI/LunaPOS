"""Unit Conversion DAG Resolver Helper.

Verifies graph traversal, cycle detection, disconnect rejection,
and factor_to_base calculation for chained unit conversions (Master_Prompt.md §4.2).
"""

from decimal import Decimal
from typing import Dict, List, Optional, Tuple, Set


class UnitConversionNode:
    def __init__(self, from_unit_id: str, to_unit_id: str, conversion_factor: Decimal, is_base_unit: bool = False):
        self.from_unit_id = str(from_unit_id)
        self.to_unit_id = str(to_unit_id)
        self.conversion_factor = Decimal(str(conversion_factor))
        self.is_base_unit = is_base_unit
        self.factor_to_base: Optional[Decimal] = None


class UnitResolverHelper:
    """Simulates and verifies the DAG unit conversion algorithm required in LunaPOS backend."""

    def __init__(self, base_unit_id: str):
        self.base_unit_id = str(base_unit_id)
        self.nodes: Dict[str, UnitConversionNode] = {}

    def add_conversion(self, from_unit_id: str, to_unit_id: str, conversion_factor: Decimal, is_base_unit: bool = False):
        if Decimal(str(conversion_factor)) <= Decimal("0"):
            raise ValueError(f"Conversion factor must be positive, got {conversion_factor}")
        self.nodes[str(from_unit_id)] = UnitConversionNode(
            from_unit_id=str(from_unit_id),
            to_unit_id=str(to_unit_id),
            conversion_factor=Decimal(str(conversion_factor)),
            is_base_unit=is_base_unit
        )

    def resolve_all(self) -> Dict[str, Decimal]:
        """Resolves factor_to_base for all registered units.

        Raises:
            ValueError: If a cycle is detected or a unit does not resolve to base_unit_id.
        Returns:
            Dict mapping unit_id -> factor_to_base.
        """
        # Ensure base unit is present
        if self.base_unit_id not in self.nodes:
            raise ValueError(f"Base unit {self.base_unit_id} is missing from conversion table")

        base_node = self.nodes[self.base_unit_id]
        if not base_node.is_base_unit or base_node.to_unit_id != self.base_unit_id or base_node.conversion_factor != Decimal("1"):
            raise ValueError(f"Invalid base unit configuration: {base_node.__dict__}")

        resolved_factors: Dict[str, Decimal] = {self.base_unit_id: Decimal("1.0000")}

        for unit_id in self.nodes:
            if unit_id == self.base_unit_id:
                continue

            visited: List[str] = [unit_id]
            curr_id = unit_id
            cumulative_factor = Decimal("1.0000")

            while curr_id != self.base_unit_id:
                if curr_id not in self.nodes:
                    raise ValueError(f"Unit '{curr_id}' is disconnected: target unit does not exist")

                node = self.nodes[curr_id]
                cumulative_factor *= node.conversion_factor
                next_id = node.to_unit_id

                if next_id in visited:
                    cycle_path = " -> ".join(visited + [next_id])
                    raise ValueError(f"Circular unit conversion loop detected: {cycle_path}")

                visited.append(next_id)
                curr_id = next_id

            resolved_factors[unit_id] = cumulative_factor.quantize(Decimal("0.0001"))

        return resolved_factors
