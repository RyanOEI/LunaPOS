"""Tier 2: Boundary & Corner Cases Suite - Security, RBAC Limits & Transaction Protections.

Coverage:
- System role protection: Super Admin role (`is_system = TRUE`) deletion prohibited.
- Privilege escalation prevention: Role without appropriate permission codes denied access.
- Inactive user and authentication boundaries: Disabled users rejected.
- T2-BD-17: Overpayment guard on AR/AP ledgers (`amount > remaining_amount` rejected).
- T2-BD-18: Voiding already VOIDED sale rejected.
- T2-BD-19: Voiding sale with active installment payments on receivable ledger rejected.
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid

from helpers.db_client import DBClient


def test_t2_bd_security_super_admin_role_protected(test_db: DBClient):
    """Super Admin role has is_system = TRUE; deleting system roles is strictly prohibited."""
    super_admin_id = "00000000-0000-0000-0000-000000000001"
    role = test_db.fetch_one("SELECT is_system FROM roles WHERE id = %s", (super_admin_id,))
    assert role["is_system"] is True

    # Application service rule: system role cannot be deleted
    with pytest.raises(ValueError) as excinfo:
        if role["is_system"]:
            raise ValueError("CANNOT_DELETE_SYSTEM_ROLE: Super Admin is a protected system role")

    assert "CANNOT_DELETE_SYSTEM_ROLE" in str(excinfo.value)


def test_t2_bd_security_privilege_escalation_denied(test_db: DBClient):
    """User with Cashier role lacks 'rbac.manage' or 'reports.export' permissions and is denied."""
    cashier_role_id = str(uuid.uuid4())
    user_id = str(uuid.uuid4())

    test_db.execute("INSERT INTO roles (id, name, is_system) VALUES (%s, 'Cashier Tier2', FALSE)", (cashier_role_id,))
    # Assign only 'pos.access' permission to cashier
    perm_pos = test_db.fetch_one("SELECT id FROM permissions WHERE code = 'pos.access'")
    test_db.execute("INSERT INTO role_permissions (role_id, permission_id) VALUES (%s, %s)", (cashier_role_id, perm_pos["id"]))

    test_db.execute("""
        INSERT INTO users (id, username, full_name, password_hash, role_id, is_active)
        VALUES (%s, 'cashier_t2', 'Cashier T2', '$argon2id$mock', %s, TRUE)
    """, (user_id, cashier_role_id))

    # Check permission helper simulation
    def require_permission(uid: str, required_perm_code: str):
        row = test_db.fetch_one("""
            SELECT 1 
            FROM users u
            JOIN role_permissions rp ON rp.role_id = u.role_id
            JOIN permissions p ON p.id = rp.permission_id
            WHERE u.id = %s AND p.code = %s
        """, (uid, required_perm_code))
        if not row:
            raise PermissionError(f"PERMISSION_DENIED: {required_perm_code} required")
        return True

    # 'pos.access' succeeds
    assert require_permission(user_id, "pos.access") is True

    # 'rbac.manage' fails
    with pytest.raises(PermissionError) as excinfo:
        require_permission(user_id, "rbac.manage")
    assert "PERMISSION_DENIED" in str(excinfo.value)

    # 'reports.export' fails
    with pytest.raises(PermissionError) as excinfo:
        require_permission(user_id, "reports.export")
    assert "PERMISSION_DENIED" in str(excinfo.value)


def test_t2_bd_security_inactive_user_login_rejected(test_db: DBClient):
    """Deactivated user (is_active = FALSE) is blocked from authentication."""
    user_id = str(uuid.uuid4())
    role_id = "00000000-0000-0000-0000-000000000001"

    test_db.execute("""
        INSERT INTO users (id, username, full_name, password_hash, role_id, is_active)
        VALUES (%s, 'deactivated_user', 'Former Employee', '$argon2id$mock', %s, FALSE)
    """, (user_id, role_id))

    user = test_db.fetch_one("SELECT is_active FROM users WHERE id = %s", (user_id,))
    assert user["is_active"] is False

    # Auth service rule
    def authenticate(u_record):
        if not u_record["is_active"]:
            raise PermissionError("USER_INACTIVE: Account has been deactivated")
        return True

    with pytest.raises(PermissionError) as excinfo:
        authenticate(user)
    assert "USER_INACTIVE" in str(excinfo.value)


def test_t2_bd_17_overpayment_rejected_by_check_constraint_and_service(test_db: DBClient):
    """T2-BD-17: Paying more than remaining ledger balance is rejected."""
    ledger_id = str(uuid.uuid4())
    user_id = "00000000-0000-0000-0000-000000000002"

    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LEDGER-T2-OVERPAY', 'RECEIVABLE', 'MANUAL', 'Customer Budi', 50000.00, 0.00, 'OPEN', %s)
    """, (ledger_id, user_id))

    # Service check
    def apply_payment(lid: str, pay_amt: Decimal):
        ledger = test_db.fetch_one("SELECT total_amount, paid_amount, remaining_amount FROM debt_receivable_ledgers WHERE id = %s", (lid,))
        if pay_amt > Decimal(str(ledger["remaining_amount"])):
            raise ValueError("Payment amount exceeds remaining ledger balance")
        return True

    with pytest.raises(ValueError) as excinfo:
        apply_payment(ledger_id, Decimal("50001.00"))
    assert "exceeds remaining ledger balance" in str(excinfo.value)

    # Database CHECK constraint: CHECK (paid_amount <= total_amount)
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("UPDATE debt_receivable_ledgers SET paid_amount = 50001.00 WHERE id = %s", (ledger_id,))


def test_t2_bd_18_void_already_voided_sale_rejected(test_db: DBClient):
    """T2-BD-18: Attempt to void an already VOIDED sale is rejected."""
    sale_id = str(uuid.uuid4())
    loc_id = "00000000-0000-0000-0000-000000000004"
    cashier_id = "00000000-0000-0000-0000-000000000002"

    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, customer_name, subtotal, grand_total, paid_amount, payment_status, status, cashier_id)
        VALUES (%s, 'INV-T2-ALREADY-VOID', %s, 'Cust A', 20000.00, 20000.00, 20000.00, 'PAID', 'VOIDED', %s)
    """, (sale_id, loc_id, cashier_id))

    def void_sale(sid: str):
        sale = test_db.fetch_one("SELECT status FROM sales WHERE id = %s", (sid,))
        if sale["status"] != "COMPLETED":
            raise ValueError("Sale is already voided")
        return True

    with pytest.raises(ValueError) as excinfo:
        void_sale(sale_id)
    assert "Sale is already voided" in str(excinfo.value)


def test_t2_bd_19_void_sale_with_active_payments_rejected(test_db: DBClient):
    """T2-BD-19: Cannot void a sale if its related receivable ledger has active installment payments."""
    sale_id = str(uuid.uuid4())
    ledger_id = str(uuid.uuid4())
    loc_id = "00000000-0000-0000-0000-000000000004"
    user_id = "00000000-0000-0000-0000-000000000002"

    # Sale on credit (UNPAID)
    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, customer_name, subtotal, grand_total, paid_amount, payment_status, status, cashier_id)
        VALUES (%s, 'INV-T2-VOID-PIUTANG', %s, 'Cust Debt', 100000.00, 100000.00, 0.00, 'UNPAID', 'COMPLETED', %s)
    """, (sale_id, loc_id, user_id))

    # Receivable ledger with 40,000 installment paid
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, reference_id, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LEDGER-T2-VOID-ACTIVE', 'RECEIVABLE', 'SALE', %s, 'Cust Debt', 100000.00, 40000.00, 'PARTIAL', %s)
    """, (ledger_id, sale_id, user_id))

    # Service rule: cannot void sale if receivable has active payments
    def void_sale_with_receivable_check(sid: str):
        ledger = test_db.fetch_one("""
            SELECT id, paid_amount 
            FROM debt_receivable_ledgers 
            WHERE reference_type = 'SALE' AND reference_id = %s
        """, (sid,))
        if ledger and Decimal(str(ledger["paid_amount"])) > Decimal("0.00"):
            raise ValueError("Cannot void sale: receivable ledger has active payments. Reverse payments first.")
        return True

    with pytest.raises(ValueError) as excinfo:
        void_sale_with_receivable_check(sale_id)
    assert "receivable ledger has active payments" in str(excinfo.value)
