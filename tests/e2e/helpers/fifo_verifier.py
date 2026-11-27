"""FIFO Inventory Depletion and COGS Verification Helper.

Simulates and verifies FIFO batch allocations, COGS calculation,
insufficient stock rollbacks, and void restorations (Master_Prompt.md §4.3).
"""

from decimal import Decimal
from typing import List, Dict, Tuple, Any
from dataclasses import dataclass, field
import datetime


@dataclass
class InventoryBatchState:
    id: str
    batch_number: str
    received_at: datetime.datetime
    remaining_qty: Decimal
    unit_cost_base: Decimal
    initial_qty: Decimal


@dataclass
class AllocationResult:
    batch_id: str
    batch_number: str
    qty_allocated: Decimal
    unit_cost_base: Decimal
    cogs: Decimal


class FIFOVerifier:
    """Independent FIFO engine verification oracle."""

    @staticmethod
    def deplete(
        batches: List[InventoryBatchState],
        qty_needed: Decimal
    ) -> Tuple[List[AllocationResult], Decimal, List[InventoryBatchState]]:
        """Simulates FIFO depletion on ordered batches.

        Returns:
            Tuple of:
            - List of AllocationResult
            - Total FIFO COGS
            - Updated batches state
        Raises:
            ValueError: If total remaining stock across batches < qty_needed
        """
        qty_needed = Decimal(str(qty_needed))
        if qty_needed <= Decimal("0"):
            raise ValueError(f"Quantity needed must be positive, got {qty_needed}")

        # Batches must be sorted by received_at ASC, id ASC
        sorted_batches = sorted(batches, key=lambda b: (b.received_at, b.id))
        total_available = sum((b.remaining_qty for b in sorted_batches), Decimal("0"))

        if total_available < qty_needed:
            raise ValueError(
                f"Insufficient stock: requested {qty_needed:.4f}, available {total_available:.4f}"
            )

        allocations: List[AllocationResult] = []
        total_cogs = Decimal("0")
        qty_remaining_to_deplete = qty_needed

        updated_batches: List[InventoryBatchState] = []

        for b in sorted_batches:
            if qty_remaining_to_deplete <= Decimal("0"):
                updated_batches.append(InventoryBatchState(
                    id=b.id,
                    batch_number=b.batch_number,
                    received_at=b.received_at,
                    remaining_qty=b.remaining_qty,
                    unit_cost_base=b.unit_cost_base,
                    initial_qty=b.initial_qty
                ))
                continue

            if b.remaining_qty <= Decimal("0"):
                updated_batches.append(b)
                continue

            take_qty = min(b.remaining_qty, qty_remaining_to_deplete)
            cogs = (take_qty * b.unit_cost_base).quantize(Decimal("0.01"))
            total_cogs += cogs

            allocations.append(AllocationResult(
                batch_id=b.id,
                batch_number=b.batch_number,
                qty_allocated=take_qty,
                unit_cost_base=b.unit_cost_base,
                cogs=cogs
            ))

            new_remaining = b.remaining_qty - take_qty
            qty_remaining_to_deplete -= take_qty

            updated_batches.append(InventoryBatchState(
                id=b.id,
                batch_number=b.batch_number,
                received_at=b.received_at,
                remaining_qty=new_remaining,
                unit_cost_base=b.unit_cost_base,
                initial_qty=b.initial_qty
            ))

        return allocations, total_cogs, updated_batches

    @staticmethod
    def restore(
        batches: List[InventoryBatchState],
        allocations: List[AllocationResult]
    ) -> List[InventoryBatchState]:
        """Restores batch remaining quantities when a transaction is voided."""
        batch_map = {b.id: InventoryBatchState(
            id=b.id,
            batch_number=b.batch_number,
            received_at=b.received_at,
            remaining_qty=b.remaining_qty,
            unit_cost_base=b.unit_cost_base,
            initial_qty=b.initial_qty
        ) for b in batches}

        for alloc in allocations:
            if alloc.batch_id not in batch_map:
                raise ValueError(f"Batch {alloc.batch_id} not found in inventory batches to restore")
            target = batch_map[alloc.batch_id]
            restored_qty = target.remaining_qty + alloc.qty_allocated
            if restored_qty > target.initial_qty:
                raise ValueError(f"Restored qty {restored_qty} exceeds initial qty {target.initial_qty}")
            target.remaining_qty = restored_qty

        return list(batch_map.values())
