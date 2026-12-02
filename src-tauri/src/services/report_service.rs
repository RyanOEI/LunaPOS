use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use rust_decimal_macros::dec;
use sqlx::{PgPool, Postgres, QueryBuilder, Row};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::auth::AuditLog;
use crate::models::reports::{
    AgingArApData, AgingBucketSummary, AgingFilter, AgingLedgerRow, AgingPaymentHistoryRow,
    AuditTrailData, AuditTrailFilter, ExpiryBatchRow, FilterOptionItem, GrossProfitCategoryRow,
    GrossProfitInvoiceRow, GrossProfitProductRow, GrossProfitReportData, InventoryUnitBreakdown,
    InventoryValuationData, InventoryValuationItem, LowStockAlertDetailRow, LowStockExpiryData,
    LowStockExpiryFilter, ProductFilterOption, ReportFilter, ReportFilterOptions,
    SalesByCashierRow, SalesByCategoryRow, SalesByPaymentMethodRow, SalesByProductRow,
    SalesReportData, SalesReportItem, StockCardFilter, StockCardMovementItem, StockCardReportData,
    UserFilterOption, ValuationCategorySummary, ValuationLocationSummary,
};
use crate::services::escape_ilike;

fn compute_margin_percent(net_sales: Decimal, gross_profit: Decimal) -> Decimal {
    if net_sales > Decimal::ZERO {
        ((gross_profit * dec!(100)) / net_sales).round_dp(2)
    } else {
        Decimal::ZERO
    }
}

fn non_empty(opt: &Option<String>) -> Option<String> {
    opt.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn push_sales_common_filters<'a>(
    qb: &mut QueryBuilder<'a, Postgres>,
    filter: &'a ReportFilter,
    default_completed_only: bool,
) {
    if let Some(start) = filter.start_date {
        qb.push(" AND s.sale_date >= ");
        qb.push_bind(start);
    }
    if let Some(end) = filter.end_date {
        qb.push(" AND s.sale_date <= ");
        qb.push_bind(end);
    }
    if let Some(loc) = filter.location_id {
        qb.push(" AND s.location_id = ");
        qb.push_bind(loc);
    }
    if let Some(cashier) = filter.cashier_id {
        qb.push(" AND s.cashier_id = ");
        qb.push_bind(cashier);
    }
    if let Some(pm) = non_empty(&filter.payment_method) {
        let pm_upper = pm.to_uppercase();
        if pm_upper != "ALL" {
            // Contract (T5-05): select invoices that have at least one payment leg
            // matching `payment_method`. Invoice/product/category/cashier/KPI totals
            // reflect the full matched invoices, while `sales_report.by_payment_method`
            // sums only the net collected leg(s) for `payment_method`.
            qb.push(" AND EXISTS (SELECT 1 FROM sale_payments sp_f WHERE sp_f.sale_id = s.id AND sp_f.payment_method = ");
            qb.push_bind(pm_upper);
            qb.push(")");
        }
    }
    if let Some(status_raw) = non_empty(&filter.status) {
        let st_upper = status_raw.to_uppercase();
        match st_upper.as_str() {
            "ALL" => {}
            "COMPLETED" | "VOIDED" => {
                qb.push(" AND s.status = ");
                qb.push_bind(st_upper);
            }
            "PAID" | "PARTIAL" | "UNPAID" => {
                qb.push(" AND s.status = 'COMPLETED' AND s.payment_status = ");
                qb.push_bind(st_upper);
            }
            _ => {
                qb.push(" AND s.status = ");
                qb.push_bind(st_upper);
            }
        }
    } else if default_completed_only {
        qb.push(" AND s.status = 'COMPLETED'");
    }
}

fn round_money(val: Decimal) -> Decimal {
    val.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

/// Allocates `total` (rounded to 2 dp) proportionally across `weights` using the
/// Largest Remainder (Hamilton) method so that the returned slices sum *exactly* to `total`.
fn allocate_proportional(total: Decimal, weights: &[Decimal]) -> Vec<Decimal> {
    if weights.is_empty() {
        return Vec::new();
    }
    let total = round_money(total);
    if total == Decimal::ZERO {
        return vec![Decimal::ZERO; weights.len()];
    }

    let positive_weights: Vec<Decimal> = weights
        .iter()
        .map(|&w| if w > Decimal::ZERO { w } else { Decimal::ZERO })
        .collect();
    let weight_sum: Decimal = positive_weights.iter().copied().sum();

    let effective_weights: Vec<Decimal> = if weight_sum > Decimal::ZERO {
        positive_weights
    } else {
        vec![Decimal::ONE; weights.len()]
    };
    let effective_sum: Decimal = effective_weights.iter().copied().sum();

    let mut allocated = Vec::with_capacity(weights.len());
    let mut remainders: Vec<(usize, Decimal)> = Vec::with_capacity(weights.len());

    for (idx, &w) in effective_weights.iter().enumerate() {
        let exact = (total * w) / effective_sum;
        let floored = exact.round_dp_with_strategy(2, RoundingStrategy::ToNegativeInfinity);
        let rem = exact - floored;
        allocated.push(floored);
        remainders.push((idx, rem));
    }

    let floored_sum: Decimal = allocated.iter().copied().sum();
    let mut diff_cents = ((total - floored_sum) * dec!(100))
        .round_dp(0)
        .to_i64()
        .unwrap_or(0);

    if diff_cents > 0 {
        remainders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for &(idx, _) in remainders.iter().take(diff_cents as usize) {
            allocated[idx] += dec!(0.01);
        }
        let allocated_sum: Decimal = allocated.iter().copied().sum();
        diff_cents = ((total - allocated_sum) * dec!(100))
            .round_dp(0)
            .to_i64()
            .unwrap_or(0);
    }

    if diff_cents > 0 {
        allocated[0] += Decimal::new(diff_cents, 2);
    } else if diff_cents < 0 {
        let mut remaining = -diff_cents;
        remainders.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        for &(idx, _) in &remainders {
            if remaining == 0 {
                break;
            }
            allocated[idx] -= dec!(0.01);
            remaining -= 1;
        }
    }

    allocated
}

struct AllocatedSaleItem {
    product_id: Uuid,
    sku: String,
    product_name: String,
    category_id: Uuid,
    category_name: String,
    qty_base: Decimal,
    base_unit_symbol: String,
    item_discount: Decimal,
    gross_sales: Decimal,
    allocated_discount: Decimal,
    net_sales: Decimal,
    allocated_tax: Decimal,
    grand_total: Decimal,
    cogs_fifo: Decimal,
    is_matched: bool,
}

struct AllocatedSale {
    sale_id: Uuid,
    invoice_number: String,
    sale_date: DateTime<Utc>,
    location_name: String,
    cashier_id: Uuid,
    cashier_username: String,
    cashier_name: String,
    customer_name: Option<String>,
    payment_status: String,
    status: String,
    sale_subtotal: Decimal,
    sale_discount: Decimal,
    sale_tax: Decimal,
    sale_grand_total: Decimal,
    items: Vec<AllocatedSaleItem>,
    all_payment_methods: Vec<String>,
    /// Each entry represents one `sale_payments` row: (payment_method, raw_amount, allocated_per_item)
    payment_allocations: Vec<(String, Decimal, Vec<Decimal>)>,
}

async fn load_allocated_sales(
    pool: &PgPool,
    filter: &ReportFilter,
    default_completed_only: bool,
    include_payments: bool,
) -> Result<Vec<AllocatedSale>, AppError> {
    let mut qb_sales = QueryBuilder::<Postgres>::new(
        r#"
        SELECT s.id AS sale_id,
               s.invoice_number,
               s.sale_date,
               sl.name AS location_name,
               s.cashier_id,
               u.username AS cashier_username,
               u.full_name AS cashier_name,
               s.customer_name,
               s.subtotal,
               s.discount_amount,
               s.tax_amount,
               s.grand_total,
               s.change_amount,
               s.payment_status,
               s.status
        FROM sales s
        JOIN storage_locations sl ON sl.id = s.location_id
        JOIN users u ON u.id = s.cashier_id
        WHERE 1=1
        "#,
    );
    push_sales_common_filters(&mut qb_sales, filter, default_completed_only);

    let search_pat = non_empty(&filter.search).map(|s| format!("%{}%", escape_ilike(&s)));
    if filter.category_id.is_some() || filter.product_id.is_some() || search_pat.is_some() {
        qb_sales.push(
            r#" AND EXISTS (
                SELECT 1
                FROM sale_items si_f
                JOIN products p_f ON p_f.id = si_f.product_id
                WHERE si_f.sale_id = s.id"#,
        );
        if let Some(cat_id) = filter.category_id {
            qb_sales.push(" AND p_f.category_id = ");
            qb_sales.push_bind(cat_id);
        }
        if let Some(prod_id) = filter.product_id {
            qb_sales.push(" AND si_f.product_id = ");
            qb_sales.push_bind(prod_id);
        }
        if let Some(ref pat) = search_pat {
            qb_sales.push(" AND (s.invoice_number ILIKE ");
            qb_sales.push_bind(pat.clone());
            qb_sales.push(" ESCAPE '\\' OR COALESCE(s.customer_name, '') ILIKE ");
            qb_sales.push_bind(pat.clone());
            qb_sales.push(" ESCAPE '\\' OR p_f.name ILIKE ");
            qb_sales.push_bind(pat.clone());
            qb_sales.push(" ESCAPE '\\' OR p_f.sku ILIKE ");
            qb_sales.push_bind(pat.clone());
            qb_sales.push(" ESCAPE '\\')");
        }
        qb_sales.push(")");
    }
    qb_sales.push(" ORDER BY s.sale_date DESC, s.created_at DESC");

    let sale_rows = qb_sales.build().fetch_all(pool).await?;
    if sale_rows.is_empty() {
        return Ok(Vec::new());
    }

    let sale_ids: Vec<Uuid> = sale_rows.iter().map(|r| r.get("sale_id")).collect();

    struct RawItem {
        product_id: Uuid,
        sku: String,
        product_name: String,
        category_id: Uuid,
        category_name: String,
        qty_base: Decimal,
        base_unit_symbol: String,
        item_discount: Decimal,
        gross_sales: Decimal,
        cogs_fifo: Decimal,
        is_matched: bool,
    }

    let item_rows = sqlx::query(
        r#"
        SELECT si.sale_id,
               si.product_id,
               p.sku,
               p.name AS product_name,
               p.category_id,
               c.name AS category_name,
               si.qty_base,
               bu.symbol AS base_unit_symbol,
               si.discount_amount AS item_discount,
               si.subtotal AS item_subtotal,
               si.total_cogs_fifo,
               (
                   ($2::UUID IS NULL OR p.category_id = $2)
                   AND ($3::UUID IS NULL OR si.product_id = $3)
                   AND (
                       $4::TEXT IS NULL
                       OR s.invoice_number ILIKE $4 ESCAPE '\'
                       OR COALESCE(s.customer_name, '') ILIKE $4 ESCAPE '\'
                       OR p.name ILIKE $4 ESCAPE '\'
                       OR p.sku ILIKE $4 ESCAPE '\'
                   )
               ) AS is_matched
        FROM sale_items si
        JOIN sales s ON s.id = si.sale_id
        JOIN products p ON p.id = si.product_id
        JOIN categories c ON c.id = p.category_id
        JOIN units bu ON bu.id = p.base_unit_id
        WHERE si.sale_id = ANY($1)
        ORDER BY si.sale_id ASC, si.id ASC
        "#,
    )
    .bind(&sale_ids)
    .bind(filter.category_id)
    .bind(filter.product_id)
    .bind(search_pat.as_deref())
    .fetch_all(pool)
    .await?;

    let mut items_by_sale: HashMap<Uuid, Vec<RawItem>> = HashMap::new();
    for r in item_rows {
        let sale_id: Uuid = r.get("sale_id");
        items_by_sale.entry(sale_id).or_default().push(RawItem {
            product_id: r.get("product_id"),
            sku: r.get("sku"),
            product_name: r.get("product_name"),
            category_id: r.get("category_id"),
            category_name: r.get("category_name"),
            qty_base: r.get("qty_base"),
            base_unit_symbol: r.get("base_unit_symbol"),
            item_discount: r.get("item_discount"),
            gross_sales: r.get("item_subtotal"),
            cogs_fifo: r.get("total_cogs_fifo"),
            is_matched: r.get("is_matched"),
        });
    }

    let mut payments_by_sale: HashMap<Uuid, Vec<(String, Decimal)>> = HashMap::new();
    if include_payments {
        let payment_rows = sqlx::query(
            r#"
            SELECT sp.sale_id, sp.payment_method, sp.amount
            FROM sale_payments sp
            WHERE sp.sale_id = ANY($1)
            ORDER BY sp.sale_id ASC, sp.id ASC
            "#,
        )
        .bind(&sale_ids)
        .fetch_all(pool)
        .await?;

        for r in payment_rows {
            let sale_id: Uuid = r.get("sale_id");
            let method: String = r.get("payment_method");
            let amount: Decimal = r.get("amount");
            payments_by_sale
                .entry(sale_id)
                .or_default()
                .push((method, amount));
        }
    }

    let mut allocated_sales = Vec::with_capacity(sale_rows.len());
    for sr in sale_rows {
        let sale_id: Uuid = sr.get("sale_id");
        let sale_subtotal: Decimal = sr.get("subtotal");
        let sale_discount: Decimal = sr.get("discount_amount");
        let sale_tax: Decimal = sr.get("tax_amount");
        let sale_grand_total: Decimal = sr.get("grand_total");
        let sale_change_amount: Decimal = sr.get("change_amount");

        let raw_items = items_by_sale.remove(&sale_id).unwrap_or_default();
        let gross_weights: Vec<Decimal> = raw_items.iter().map(|it| it.gross_sales).collect();
        let disc_alloc = allocate_proportional(sale_discount, &gross_weights);
        let net_alloc: Vec<Decimal> = raw_items
            .iter()
            .zip(disc_alloc.iter())
            .map(|(it, &d)| it.gross_sales - d)
            .collect();
        let tax_alloc = allocate_proportional(sale_tax, &net_alloc);

        let expected_grand = (sale_subtotal - sale_discount) + sale_tax;
        let grand_alloc: Vec<Decimal> = if sale_grand_total == expected_grand {
            net_alloc
                .iter()
                .zip(tax_alloc.iter())
                .map(|(&n, &t)| n + t)
                .collect()
        } else {
            allocate_proportional(sale_grand_total, &net_alloc)
        };

        let items: Vec<AllocatedSaleItem> = raw_items
            .into_iter()
            .enumerate()
            .map(|(idx, it)| AllocatedSaleItem {
                product_id: it.product_id,
                sku: it.sku,
                product_name: it.product_name,
                category_id: it.category_id,
                category_name: it.category_name,
                qty_base: it.qty_base,
                base_unit_symbol: it.base_unit_symbol,
                item_discount: it.item_discount,
                gross_sales: it.gross_sales,
                allocated_discount: disc_alloc[idx],
                net_sales: net_alloc[idx],
                allocated_tax: tax_alloc[idx],
                grand_total: grand_alloc[idx],
                cogs_fifo: it.cogs_fifo,
                is_matched: it.is_matched,
            })
            .collect();

        let mut raw_payments = payments_by_sale.remove(&sale_id).unwrap_or_default();
        let all_payment_methods: Vec<String> = raw_payments
            .iter()
            .map(|(m, _)| m.clone())
            .collect::<BTreeSet<String>>()
            .into_iter()
            .collect();

        // Deduct cash change from CASH payment row(s) so payment method totals
        // reflect net collected cash (matching grand_total) while preserving
        // raw tendered amounts in sale_payments for receipt printing.
        if sale_change_amount > Decimal::ZERO {
            let mut remaining_change = sale_change_amount;
            for (method, amount) in raw_payments.iter_mut() {
                if method == "CASH" && remaining_change > Decimal::ZERO {
                    let deduct = (*amount).min(remaining_change);
                    *amount -= deduct;
                    remaining_change -= deduct;
                }
            }
        }

        let mut payment_allocations: Vec<(String, Decimal, Vec<Decimal>)> = raw_payments
            .into_iter()
            .map(|(method, amount)| {
                let allocs = allocate_proportional(amount, &grand_alloc);
                (method, amount, allocs)
            })
            .collect();

        // When total payments match grand_total across split payments, reconcile item column sums
        // so that SUM(allocated payments per item) == grand_total of each item.
        let total_paid_sum: Decimal = payment_allocations.iter().map(|(_, amt, _)| *amt).sum();
        if total_paid_sum == sale_grand_total
            && payment_allocations.len() > 1
            && !grand_alloc.is_empty()
        {
            let n_items = grand_alloc.len();
            let max_iters = n_items * payment_allocations.len() * 2 + 10;
            for _ in 0..max_iters {
                let mut col_sums = vec![Decimal::ZERO; n_items];
                for (_, _, allocs) in &payment_allocations {
                    for (i, &val) in allocs.iter().enumerate() {
                        col_sums[i] += val;
                    }
                }
                let over_idx = (0..n_items).find(|&i| col_sums[i] > grand_alloc[i]);
                let under_idx = (0..n_items).find(|&i| col_sums[i] < grand_alloc[i]);
                let (Some(io), Some(iu)) = (over_idx, under_idx) else {
                    break;
                };
                if let Some((_, _, allocs)) = payment_allocations
                    .iter_mut()
                    .find(|(_, _, allocs)| allocs[io] >= dec!(0.01))
                {
                    allocs[io] -= dec!(0.01);
                    allocs[iu] += dec!(0.01);
                } else {
                    break;
                }
            }
        }

        allocated_sales.push(AllocatedSale {
            sale_id,
            invoice_number: sr.get("invoice_number"),
            sale_date: sr.get("sale_date"),
            location_name: sr.get("location_name"),
            cashier_id: sr.get("cashier_id"),
            cashier_username: sr.get("cashier_username"),
            cashier_name: sr.get("cashier_name"),
            customer_name: sr.get("customer_name"),
            payment_status: sr.get("payment_status"),
            status: sr.get("status"),
            sale_subtotal,
            sale_discount,
            sale_tax,
            sale_grand_total,
            items,
            all_payment_methods,
            payment_allocations,
        });
    }

    Ok(allocated_sales)
}

/// Generates the multi-dimension Sales Report.
///
/// Split-payment `payment_method` filter contract:
/// - Invoices containing at least one payment leg with the requested `payment_method`
///   are included in `items`, KPI totals (`total_gross_sales`, `total_discount`,
///   `total_tax`, `total_net_sales`, `total_grand_sales`), `by_product`, `by_category`,
///   and `by_cashier` at full invoice/matched-item value.
/// - `by_payment_method` contains only the filtered `payment_method` leg(s), summing
///   net collected payment amounts (after deducting cash `change_amount`).
pub async fn sales_report(pool: &PgPool, filter: ReportFilter) -> Result<SalesReportData, AppError> {
    let allocated_sales = load_allocated_sales(pool, &filter, true, true).await?;

    let pm_filter = non_empty(&filter.payment_method)
        .map(|pm| pm.to_uppercase())
        .filter(|pm| pm != "ALL");

    let mut items = Vec::with_capacity(allocated_sales.len());
    let mut total_gross_sales = Decimal::ZERO;
    let mut total_discount = Decimal::ZERO;
    let mut total_tax = Decimal::ZERO;
    let mut total_net_sales = Decimal::ZERO;
    let mut total_grand_sales = Decimal::ZERO;

    struct ProdAcc {
        product_id: Uuid,
        sku: String,
        product_name: String,
        category_name: String,
        qty_base_sold: Decimal,
        base_unit_symbol: String,
        gross_sales: Decimal,
        item_discount: Decimal,
        net_sales: Decimal,
        sales: HashSet<Uuid>,
    }
    struct CatAcc {
        category_id: Uuid,
        category_name: String,
        qty_base_sold: Decimal,
        net_sales: Decimal,
        sales: HashSet<Uuid>,
    }
    struct CashierAcc {
        cashier_id: Uuid,
        cashier_username: String,
        cashier_name: String,
        transaction_count: i64,
        net_sales: Decimal,
        grand_total: Decimal,
    }
    struct PmAcc {
        payment_method: String,
        payment_count: i64,
        total_amount: Decimal,
    }

    let mut prod_map: HashMap<Uuid, ProdAcc> = HashMap::new();
    let mut cat_map: HashMap<Uuid, CatAcc> = HashMap::new();
    let mut cashier_map: HashMap<Uuid, CashierAcc> = HashMap::new();
    let mut pm_map: HashMap<String, PmAcc> = HashMap::new();

    for sale in allocated_sales {
        let (inv_subtotal, inv_discount, inv_tax, inv_net, inv_grand) = if sale.items.is_empty() {
            let net = sale.sale_subtotal - sale.sale_discount;
            (
                sale.sale_subtotal,
                sale.sale_discount,
                sale.sale_tax,
                net,
                sale.sale_grand_total,
            )
        } else {
            let mut sub = Decimal::ZERO;
            let mut disc = Decimal::ZERO;
            let mut tax = Decimal::ZERO;
            let mut net = Decimal::ZERO;
            let mut grand = Decimal::ZERO;
            for it in sale.items.iter().filter(|it| it.is_matched) {
                sub += it.gross_sales;
                disc += it.allocated_discount;
                tax += it.allocated_tax;
                net += it.net_sales;
                grand += it.grand_total;
            }
            (sub, disc, tax, net, grand)
        };

        total_gross_sales += inv_subtotal;
        total_discount += inv_discount;
        total_tax += inv_tax;
        total_net_sales += inv_net;
        total_grand_sales += inv_grand;

        items.push(SalesReportItem {
            sale_id: sale.sale_id,
            invoice_number: sale.invoice_number,
            sale_date: sale.sale_date,
            location_name: sale.location_name,
            cashier_name: sale.cashier_name.clone(),
            customer_name: sale.customer_name,
            subtotal: inv_subtotal,
            discount_amount: inv_discount,
            tax_amount: inv_tax,
            net_sales: inv_net,
            grand_total: inv_grand,
            payment_status: sale.payment_status,
            status: sale.status,
            payment_methods: sale.all_payment_methods,
        });

        for it in sale.items.iter().filter(|it| it.is_matched) {
            let p_entry = prod_map.entry(it.product_id).or_insert_with(|| ProdAcc {
                product_id: it.product_id,
                sku: it.sku.clone(),
                product_name: it.product_name.clone(),
                category_name: it.category_name.clone(),
                qty_base_sold: Decimal::ZERO,
                base_unit_symbol: it.base_unit_symbol.clone(),
                gross_sales: Decimal::ZERO,
                item_discount: Decimal::ZERO,
                net_sales: Decimal::ZERO,
                sales: HashSet::new(),
            });
            p_entry.qty_base_sold += it.qty_base;
            p_entry.gross_sales += it.gross_sales;
            p_entry.item_discount += it.item_discount;
            p_entry.net_sales += it.net_sales;
            p_entry.sales.insert(sale.sale_id);

            let c_entry = cat_map.entry(it.category_id).or_insert_with(|| CatAcc {
                category_id: it.category_id,
                category_name: it.category_name.clone(),
                qty_base_sold: Decimal::ZERO,
                net_sales: Decimal::ZERO,
                sales: HashSet::new(),
            });
            c_entry.qty_base_sold += it.qty_base;
            c_entry.net_sales += it.net_sales;
            c_entry.sales.insert(sale.sale_id);
        }

        let cash_entry = cashier_map
            .entry(sale.cashier_id)
            .or_insert_with(|| CashierAcc {
                cashier_id: sale.cashier_id,
                cashier_username: sale.cashier_username.clone(),
                cashier_name: sale.cashier_name.clone(),
                transaction_count: 0,
                net_sales: Decimal::ZERO,
                grand_total: Decimal::ZERO,
            });
        cash_entry.transaction_count += 1;
        cash_entry.net_sales += inv_net;
        cash_entry.grand_total += inv_grand;

        for (pm, raw_amt, allocs) in &sale.payment_allocations {
            if let Some(ref req_pm) = pm_filter {
                if pm != req_pm {
                    continue;
                }
            }
            let matched_amt = if sale.items.is_empty() {
                *raw_amt
            } else {
                sale.items
                    .iter()
                    .enumerate()
                    .filter(|(_, it)| it.is_matched)
                    .map(|(idx, _)| allocs[idx])
                    .sum()
            };
            let pm_entry = pm_map.entry(pm.clone()).or_insert_with(|| PmAcc {
                payment_method: pm.clone(),
                payment_count: 0,
                total_amount: Decimal::ZERO,
            });
            pm_entry.payment_count += 1;
            pm_entry.total_amount += matched_amt;
        }
    }

    let mut by_product: Vec<SalesByProductRow> = prod_map
        .into_values()
        .map(|p| SalesByProductRow {
            product_id: p.product_id,
            sku: p.sku,
            product_name: p.product_name,
            category_name: p.category_name,
            qty_base_sold: p.qty_base_sold,
            base_unit_symbol: p.base_unit_symbol,
            gross_sales: p.gross_sales,
            item_discount: p.item_discount,
            net_sales: p.net_sales,
            transaction_count: p.sales.len() as i64,
        })
        .collect();
    by_product.sort_by(|a, b| {
        b.net_sales
            .cmp(&a.net_sales)
            .then_with(|| a.product_name.cmp(&b.product_name))
    });

    let mut by_category: Vec<SalesByCategoryRow> = cat_map
        .into_values()
        .map(|c| SalesByCategoryRow {
            category_id: c.category_id,
            category_name: c.category_name,
            qty_base_sold: c.qty_base_sold,
            net_sales: c.net_sales,
            transaction_count: c.sales.len() as i64,
        })
        .collect();
    by_category.sort_by(|a, b| {
        b.net_sales
            .cmp(&a.net_sales)
            .then_with(|| a.category_name.cmp(&b.category_name))
    });

    let mut by_cashier: Vec<SalesByCashierRow> = cashier_map
        .into_values()
        .map(|c| SalesByCashierRow {
            cashier_id: c.cashier_id,
            cashier_username: c.cashier_username,
            cashier_name: c.cashier_name,
            transaction_count: c.transaction_count,
            net_sales: c.net_sales,
            grand_total: c.grand_total,
        })
        .collect();
    by_cashier.sort_by(|a, b| {
        b.net_sales
            .cmp(&a.net_sales)
            .then_with(|| a.cashier_name.cmp(&b.cashier_name))
    });

    let mut by_payment_method: Vec<SalesByPaymentMethodRow> = pm_map
        .into_values()
        .map(|pm| SalesByPaymentMethodRow {
            payment_method: pm.payment_method,
            payment_count: pm.payment_count,
            total_amount: pm.total_amount,
        })
        .collect();
    by_payment_method.sort_by(|a, b| {
        b.total_amount
            .cmp(&a.total_amount)
            .then_with(|| a.payment_method.cmp(&b.payment_method))
    });

    Ok(SalesReportData {
        total_sales_count: items.len() as i64,
        total_gross_sales,
        total_discount,
        total_tax,
        total_net_sales,
        total_grand_sales,
        items,
        by_product,
        by_category,
        by_cashier,
        by_payment_method,
    })
}

pub async fn gross_profit_report(
    pool: &PgPool,
    filter: ReportFilter,
) -> Result<GrossProfitReportData, AppError> {
    // Force COMPLETED only and clear payment_method for Gross Profit & Loss
    let mut gp_filter = filter.clone();
    gp_filter.status = Some("COMPLETED".to_string());
    gp_filter.payment_method = None;

    let allocated_sales = load_allocated_sales(pool, &gp_filter, true, false).await?;

    struct GpProdAcc {
        product_id: Uuid,
        sku: String,
        product_name: String,
        category_name: String,
        qty_base_sold: Decimal,
        base_unit_symbol: String,
        net_sales: Decimal,
        cogs_fifo: Decimal,
    }
    struct GpCatAcc {
        category_id: Uuid,
        category_name: String,
        net_sales: Decimal,
        cogs_fifo: Decimal,
    }

    let mut prod_map: HashMap<Uuid, GpProdAcc> = HashMap::new();
    let mut cat_map: HashMap<Uuid, GpCatAcc> = HashMap::new();
    let mut by_invoice = Vec::with_capacity(allocated_sales.len());

    let mut total_gross_sales = Decimal::ZERO;
    let mut total_discount = Decimal::ZERO;
    let mut total_tax = Decimal::ZERO;
    let mut total_net_sales = Decimal::ZERO;
    let mut total_cogs = Decimal::ZERO;

    for sale in allocated_sales {
        let mut inv_gross = Decimal::ZERO;
        let mut inv_discount = Decimal::ZERO;
        let mut inv_tax = Decimal::ZERO;
        let mut inv_net = Decimal::ZERO;
        let mut inv_cogs = Decimal::ZERO;

        for it in sale.items.iter().filter(|it| it.is_matched) {
            inv_gross += it.gross_sales;
            inv_discount += it.allocated_discount;
            inv_tax += it.allocated_tax;
            inv_net += it.net_sales;
            inv_cogs += it.cogs_fifo;

            let p_entry = prod_map.entry(it.product_id).or_insert_with(|| GpProdAcc {
                product_id: it.product_id,
                sku: it.sku.clone(),
                product_name: it.product_name.clone(),
                category_name: it.category_name.clone(),
                qty_base_sold: Decimal::ZERO,
                base_unit_symbol: it.base_unit_symbol.clone(),
                net_sales: Decimal::ZERO,
                cogs_fifo: Decimal::ZERO,
            });
            p_entry.qty_base_sold += it.qty_base;
            p_entry.net_sales += it.net_sales;
            p_entry.cogs_fifo += it.cogs_fifo;

            let c_entry = cat_map.entry(it.category_id).or_insert_with(|| GpCatAcc {
                category_id: it.category_id,
                category_name: it.category_name.clone(),
                net_sales: Decimal::ZERO,
                cogs_fifo: Decimal::ZERO,
            });
            c_entry.net_sales += it.net_sales;
            c_entry.cogs_fifo += it.cogs_fifo;
        }

        if sale.items.is_empty() {
            inv_gross = sale.sale_subtotal;
            inv_discount = sale.sale_discount;
            inv_tax = sale.sale_tax;
            inv_net = sale.sale_subtotal - sale.sale_discount;
        }

        let inv_gp = inv_net - inv_cogs;
        let inv_margin = compute_margin_percent(inv_net, inv_gp);

        total_gross_sales += inv_gross;
        total_discount += inv_discount;
        total_tax += inv_tax;
        total_net_sales += inv_net;
        total_cogs += inv_cogs;

        by_invoice.push(GrossProfitInvoiceRow {
            sale_id: sale.sale_id,
            invoice_number: sale.invoice_number,
            sale_date: sale.sale_date,
            cashier_name: sale.cashier_name,
            net_sales: inv_net,
            cogs_fifo: inv_cogs,
            gross_profit: inv_gp,
            gross_margin_percent: inv_margin,
        });
    }

    let mut by_product: Vec<GrossProfitProductRow> = prod_map
        .into_values()
        .map(|p| {
            let gp = p.net_sales - p.cogs_fifo;
            let margin = compute_margin_percent(p.net_sales, gp);
            GrossProfitProductRow {
                product_id: p.product_id,
                sku: p.sku,
                product_name: p.product_name,
                category_name: p.category_name,
                qty_base_sold: p.qty_base_sold,
                base_unit_symbol: p.base_unit_symbol,
                net_sales: p.net_sales,
                cogs_fifo: p.cogs_fifo,
                gross_profit: gp,
                gross_margin_percent: margin,
            }
        })
        .collect();
    by_product.sort_by(|a, b| {
        b.net_sales
            .cmp(&a.net_sales)
            .then_with(|| a.product_name.cmp(&b.product_name))
    });

    let mut by_category: Vec<GrossProfitCategoryRow> = cat_map
        .into_values()
        .map(|c| {
            let gp = c.net_sales - c.cogs_fifo;
            let margin = compute_margin_percent(c.net_sales, gp);
            GrossProfitCategoryRow {
                category_id: c.category_id,
                category_name: c.category_name,
                net_sales: c.net_sales,
                cogs_fifo: c.cogs_fifo,
                gross_profit: gp,
                gross_margin_percent: margin,
            }
        })
        .collect();
    by_category.sort_by(|a, b| {
        b.net_sales
            .cmp(&a.net_sales)
            .then_with(|| a.category_name.cmp(&b.category_name))
    });

    let total_sales_count = by_invoice.len() as i64;
    let gross_profit = total_net_sales - total_cogs;
    let gross_margin_percent = compute_margin_percent(total_net_sales, gross_profit);

    Ok(GrossProfitReportData {
        total_sales_count,
        total_gross_sales,
        total_discount,
        total_net_sales,
        total_tax,
        total_cogs,
        gross_profit,
        gross_margin_percent,
        by_product,
        by_category,
        by_invoice,
    })
}

pub async fn inventory_valuation_report(
    pool: &PgPool,
    filter: ReportFilter,
) -> Result<InventoryValuationData, AppError> {
    let mut qb = QueryBuilder::<Postgres>::new(
        r#"
        SELECT ib.id AS batch_id,
               ib.batch_number,
               ib.product_id,
               p.sku,
               p.name AS product_name,
               p.category_id,
               c.name AS category_name,
               ib.location_id,
               sl.name AS location_name,
               ib.received_at,
               ib.expiry_date,
               ib.remaining_qty_base,
               bu.symbol AS base_unit_symbol,
               ib.unit_cost_base,
               ROUND(ib.remaining_qty_base * ib.unit_cost_base, 2) AS total_value
        FROM inventory_batches ib
        JOIN products p ON p.id = ib.product_id
        JOIN categories c ON c.id = p.category_id
        JOIN storage_locations sl ON sl.id = ib.location_id
        JOIN units bu ON bu.id = p.base_unit_id
        WHERE ib.remaining_qty_base > 0
          AND p.is_active = TRUE
        "#,
    );

    if let Some(loc_id) = filter.location_id {
        qb.push(" AND ib.location_id = ");
        qb.push_bind(loc_id);
    }
    if let Some(cat_id) = filter.category_id {
        qb.push(" AND p.category_id = ");
        qb.push_bind(cat_id);
    }
    if let Some(prod_id) = filter.product_id {
        qb.push(" AND ib.product_id = ");
        qb.push_bind(prod_id);
    }
    if let Some(search) = non_empty(&filter.search) {
        let pat = format!("%{}%", escape_ilike(&search));
        qb.push(" AND (p.sku ILIKE ");
        qb.push_bind(pat.clone());
        qb.push(" ESCAPE '\\' OR p.name ILIKE ");
        qb.push_bind(pat.clone());
        qb.push(" ESCAPE '\\' OR ib.batch_number ILIKE ");
        qb.push_bind(pat);
        qb.push(" ESCAPE '\\')");
    }
    qb.push(" ORDER BY sl.name ASC, c.name ASC, p.name ASC, ib.received_at ASC, ib.id ASC");

    let rows = qb.build().fetch_all(pool).await?;

    let mut product_ids_set: HashSet<Uuid> = HashSet::new();
    for r in &rows {
        product_ids_set.insert(r.get("product_id"));
    }
    let product_ids: Vec<Uuid> = product_ids_set.iter().copied().collect();

    // Fetch active product_units once for all returned products to compute unit breakdowns
    let mut units_by_product: HashMap<Uuid, Vec<(Uuid, String, String, Decimal)>> = HashMap::new();
    if !product_ids.is_empty() {
        let unit_rows = sqlx::query(
            r#"
            SELECT pu.product_id, pu.from_unit_id AS unit_id, u.name AS unit_name, u.symbol AS unit_symbol, pu.factor_to_base
            FROM product_units pu
            JOIN units u ON u.id = pu.from_unit_id
            WHERE pu.product_id = ANY($1) AND pu.is_active = TRUE
            ORDER BY pu.factor_to_base ASC, u.name ASC
            "#,
        )
        .bind(&product_ids)
        .fetch_all(pool)
        .await?;

        for ur in unit_rows {
            let pid: Uuid = ur.get("product_id");
            units_by_product.entry(pid).or_default().push((
                ur.get("unit_id"),
                ur.get("unit_name"),
                ur.get("unit_symbol"),
                ur.get("factor_to_base"),
            ));
        }
    }

    let mut items = Vec::with_capacity(rows.len());
    let mut total_qty_base = Decimal::ZERO;
    let mut total_valuation = Decimal::ZERO;

    // Accumulators for location & category summaries
    struct GroupAcc {
        name: String,
        products: HashSet<Uuid>,
        qty: Decimal,
        val: Decimal,
    }
    let mut loc_map: BTreeMap<Uuid, GroupAcc> = BTreeMap::new();
    let mut cat_map: BTreeMap<Uuid, GroupAcc> = BTreeMap::new();

    for r in rows {
        let product_id: Uuid = r.get("product_id");
        let category_id: Uuid = r.get("category_id");
        let category_name: String = r.get("category_name");
        let location_id: Uuid = r.get("location_id");
        let location_name: String = r.get("location_name");
        let remaining_qty_base: Decimal = r.get("remaining_qty_base");
        let unit_cost_base: Decimal = r.get("unit_cost_base");
        let total_value: Decimal = r.get("total_value");

        total_qty_base += remaining_qty_base;
        total_valuation += total_value;

        let loc_acc = loc_map.entry(location_id).or_insert_with(|| GroupAcc {
            name: location_name.clone(),
            products: HashSet::new(),
            qty: Decimal::ZERO,
            val: Decimal::ZERO,
        });
        loc_acc.products.insert(product_id);
        loc_acc.qty += remaining_qty_base;
        loc_acc.val += total_value;

        let cat_acc = cat_map.entry(category_id).or_insert_with(|| GroupAcc {
            name: category_name.clone(),
            products: HashSet::new(),
            qty: Decimal::ZERO,
            val: Decimal::ZERO,
        });
        cat_acc.products.insert(product_id);
        cat_acc.qty += remaining_qty_base;
        cat_acc.val += total_value;

        let unit_conversions = units_by_product
            .get(&product_id)
            .map(|list| {
                list.iter()
                    .map(|(uid, uname, usym, factor)| {
                        let remaining_qty_in_unit = (remaining_qty_base / *factor).round_dp(4);
                        let whole_qty_in_unit = (remaining_qty_base / *factor).floor();
                        let remainder_qty_base = remaining_qty_base % *factor;
                        let unit_cost_in_unit = (unit_cost_base * *factor).round_dp(2);
                        InventoryUnitBreakdown {
                            unit_id: *uid,
                            unit_name: uname.clone(),
                            unit_symbol: usym.clone(),
                            factor_to_base: *factor,
                            remaining_qty_in_unit,
                            whole_qty_in_unit,
                            remainder_qty_base,
                            unit_cost_in_unit,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        items.push(InventoryValuationItem {
            batch_id: r.get("batch_id"),
            batch_number: r.get("batch_number"),
            product_id,
            sku: r.get("sku"),
            product_name: r.get("product_name"),
            category_id,
            category_name,
            location_id,
            location_name,
            received_at: r.get("received_at"),
            expiry_date: r.get("expiry_date"),
            remaining_qty_base,
            base_unit_symbol: r.get("base_unit_symbol"),
            unit_cost_base,
            total_value,
            unit_conversions,
        });
    }

    let mut by_location: Vec<ValuationLocationSummary> = loc_map
        .into_iter()
        .map(|(location_id, acc)| ValuationLocationSummary {
            location_id,
            location_name: acc.name,
            product_count: acc.products.len() as i64,
            total_qty_base: acc.qty,
            total_valuation: acc.val,
        })
        .collect();
    by_location.sort_by(|a, b| b.total_valuation.cmp(&a.total_valuation));

    let mut by_category: Vec<ValuationCategorySummary> = cat_map
        .into_iter()
        .map(|(category_id, acc)| ValuationCategorySummary {
            category_id,
            category_name: acc.name,
            product_count: acc.products.len() as i64,
            total_qty_base: acc.qty,
            total_valuation: acc.val,
        })
        .collect();
    by_category.sort_by(|a, b| b.total_valuation.cmp(&a.total_valuation));

    Ok(InventoryValuationData {
        total_items: product_ids_set.len(),
        total_batches: items.len(),
        total_qty_base,
        total_valuation,
        items,
        by_location,
        by_category,
    })
}

pub async fn stock_card_report(
    pool: &PgPool,
    filter: StockCardFilter,
) -> Result<StockCardReportData, AppError> {
    let prod_row = sqlx::query(
        r#"
        SELECT p.id, p.sku, p.name, bu.symbol AS base_unit_symbol
        FROM products p
        JOIN units bu ON bu.id = p.base_unit_id
        WHERE p.id = $1
        "#,
    )
    .bind(filter.product_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Product {} not found", filter.product_id)))?;

    let sku: String = prod_row.get("sku");
    let product_name: String = prod_row.get("name");
    let base_unit_symbol: String = prod_row.get("base_unit_symbol");

    let opening_balance: Decimal = if let Some(start_date) = filter.start_date {
        sqlx::query_scalar(
            r#"
            SELECT COALESCE(SUM(qty_base_delta), 0)
            FROM stock_movements
            WHERE product_id = $1
              AND ($2::UUID IS NULL OR location_id = $2)
              AND created_at < $3
            "#,
        )
        .bind(filter.product_id)
        .bind(filter.location_id)
        .bind(start_date)
        .fetch_one(pool)
        .await?
    } else {
        Decimal::ZERO
    };

    let movement_rows = sqlx::query(
        r#"
        SELECT sm.id AS movement_id,
               sm.created_at AS date,
               sm.movement_type,
               sm.location_id,
               sl.name AS location_name,
               sm.batch_id,
               ib.batch_number,
               iu.symbol AS input_unit_symbol,
               sm.input_qty,
               sm.qty_base_delta,
               sm.unit_cost_base,
               sm.reference_type,
               sm.reference_id,
               COALESCE(
                   s.invoice_number,
                   sr.receipt_number,
                   si.issue_number,
                   sa.adjustment_number,
                   st.transfer_number,
                   sm.reference_id::TEXT
               ) AS reference_number,
               sm.notes,
               u.username AS created_by_username
        FROM stock_movements sm
        JOIN storage_locations sl ON sl.id = sm.location_id
        JOIN inventory_batches ib ON ib.id = sm.batch_id
        JOIN units iu ON iu.id = sm.input_unit_id
        JOIN users u ON u.id = sm.created_by
        LEFT JOIN sales s ON sm.reference_type = 'SALE' AND s.id = sm.reference_id
        LEFT JOIN stock_receipts sr ON sm.reference_type = 'STOCK_RECEIPT' AND sr.id = sm.reference_id
        LEFT JOIN stock_issues si ON sm.reference_type = 'STOCK_ISSUE' AND si.id = sm.reference_id
        LEFT JOIN stock_adjustments sa ON sm.reference_type = 'STOCK_ADJUSTMENT' AND sa.id = sm.reference_id
        LEFT JOIN stock_transfers st ON sm.reference_type = 'STOCK_TRANSFER' AND st.id = sm.reference_id
        WHERE sm.product_id = $1
          AND ($2::UUID IS NULL OR sm.location_id = $2)
          AND ($3::TIMESTAMPTZ IS NULL OR sm.created_at >= $3)
          AND ($4::TIMESTAMPTZ IS NULL OR sm.created_at <= $4)
        ORDER BY sm.created_at ASC, sm.id ASC
        "#,
    )
    .bind(filter.product_id)
    .bind(filter.location_id)
    .bind(filter.start_date)
    .bind(filter.end_date)
    .fetch_all(pool)
    .await?;

    let mut running_balance = opening_balance;
    let mut total_in = Decimal::ZERO;
    let mut total_out = Decimal::ZERO;
    let mut movements = Vec::with_capacity(movement_rows.len());

    for r in movement_rows {
        let delta: Decimal = r.get("qty_base_delta");
        let (qty_in, qty_out) = if delta >= Decimal::ZERO {
            (delta, Decimal::ZERO)
        } else {
            (Decimal::ZERO, -delta)
        };
        total_in += qty_in;
        total_out += qty_out;
        running_balance += delta;

        movements.push(StockCardMovementItem {
            movement_id: r.get("movement_id"),
            movement_type: r.get("movement_type"),
            date: r.get("date"),
            location_id: r.get("location_id"),
            location_name: r.get("location_name"),
            batch_id: r.get("batch_id"),
            batch_number: r.get("batch_number"),
            input_unit_symbol: r.get("input_unit_symbol"),
            input_qty: r.get("input_qty"),
            qty_in,
            qty_out,
            balance: running_balance,
            unit_symbol: base_unit_symbol.clone(),
            unit_cost_base: r.get("unit_cost_base"),
            reference_type: r.get("reference_type"),
            reference_id: r.get("reference_id"),
            reference_number: r.get("reference_number"),
            notes: r.get("notes"),
            created_by_username: r.get("created_by_username"),
        });
    }

    Ok(StockCardReportData {
        product_id: filter.product_id,
        sku,
        product_name,
        base_unit_symbol,
        opening_balance,
        total_in,
        total_out,
        closing_balance: running_balance,
        movements,
    })
}

pub async fn low_stock_expiry_report(
    pool: &PgPool,
    filter: LowStockExpiryFilter,
) -> Result<LowStockExpiryData, AppError> {
    // 1. Low Stock Alerts (location-scoped when filter.location_id is provided, otherwise global v_low_stock_alerts)
    let mut qb_low = if let Some(loc_id) = filter.location_id {
        let mut qb = QueryBuilder::<Postgres>::new(
            r#"
            WITH stock_totals AS (
                SELECT ib.product_id, COALESCE(SUM(ib.remaining_qty_base), 0) AS current_qty_base
                FROM inventory_batches ib
                WHERE ib.remaining_qty_base > 0
                  AND ib.location_id = "#,
        );
        qb.push_bind(loc_id);
        qb.push(
            r#"
                GROUP BY ib.product_id
            ),
            v AS (
                SELECT p.id AS product_id,
                       p.sku,
                       p.name AS product_name,
                       p.category_id,
                       c.name AS category_name,
                       COALESCE(st.current_qty_base, 0) AS current_qty_base,
                       bu.symbol AS base_unit_symbol,
                       p.min_stock_qty,
                       mu.symbol AS min_stock_unit_symbol,
                       (p.min_stock_qty * pu_min.factor_to_base) AS min_stock_base_threshold,
                       p.reorder_point_qty,
                       ru.symbol AS reorder_point_unit_symbol,
                       (p.reorder_point_qty * pu_rop.factor_to_base) AS reorder_point_base_threshold,
                       CASE
                           WHEN COALESCE(st.current_qty_base, 0) <= (p.min_stock_qty * pu_min.factor_to_base) THEN 'CRITICAL_MIN_STOCK'
                           WHEN COALESCE(st.current_qty_base, 0) <= (p.reorder_point_qty * pu_rop.factor_to_base) THEN 'REORDER_POINT'
                           ELSE 'OK'
                       END AS alert_level
                FROM products p
                JOIN categories c ON c.id = p.category_id
                JOIN units bu ON bu.id = p.base_unit_id
                JOIN units mu ON mu.id = p.min_stock_unit_id
                JOIN units ru ON ru.id = p.reorder_point_unit_id
                JOIN product_units pu_min ON pu_min.product_id = p.id AND pu_min.from_unit_id = p.min_stock_unit_id
                JOIN product_units pu_rop ON pu_rop.product_id = p.id AND pu_rop.from_unit_id = p.reorder_point_unit_id
                LEFT JOIN stock_totals st ON st.product_id = p.id
                WHERE p.is_active = TRUE
                  AND (
                      COALESCE(st.current_qty_base, 0) <= (p.min_stock_qty * pu_min.factor_to_base)
                      OR COALESCE(st.current_qty_base, 0) <= (p.reorder_point_qty * pu_rop.factor_to_base)
                  )
            )
            SELECT v.product_id,
                   v.sku,
                   v.product_name,
                   v.category_id,
                   v.category_name,
                   v.current_qty_base,
                   v.base_unit_symbol,
                   v.min_stock_qty,
                   v.min_stock_unit_symbol,
                   v.min_stock_base_threshold,
                   v.reorder_point_qty,
                   v.reorder_point_unit_symbol,
                   v.reorder_point_base_threshold,
                   v.alert_level
            FROM v
            WHERE 1=1
            "#,
        );
        qb
    } else {
        QueryBuilder::<Postgres>::new(
            r#"
            SELECT v.product_id,
                   v.sku,
                   v.product_name,
                   v.category_id,
                   v.category_name,
                   v.current_qty_base,
                   v.base_unit_symbol,
                   v.min_stock_qty,
                   v.min_stock_unit_symbol,
                   v.min_stock_base_threshold,
                   v.reorder_point_qty,
                   v.reorder_point_unit_symbol,
                   v.reorder_point_base_threshold,
                   v.alert_level
            FROM (
                SELECT g.*, p.category_id, c.name AS category_name
                FROM v_low_stock_alerts g
                JOIN products p ON p.id = g.product_id
                JOIN categories c ON c.id = p.category_id
            ) v
            WHERE 1=1
            "#,
        )
    };
    if let Some(cat_id) = filter.category_id {
        qb_low.push(" AND v.category_id = ");
        qb_low.push_bind(cat_id);
    }
    if let Some(lvl) = non_empty(&filter.alert_level) {
        let lvl_upper = lvl.to_uppercase();
        if lvl_upper != "ALL" {
            qb_low.push(" AND v.alert_level = ");
            qb_low.push_bind(lvl_upper);
        }
    }
    qb_low.push(" ORDER BY CASE WHEN v.alert_level = 'CRITICAL_MIN_STOCK' THEN 0 ELSE 1 END, v.product_name ASC");

    let low_stock_items: Vec<LowStockAlertDetailRow> = qb_low
        .build()
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|r| LowStockAlertDetailRow {
            product_id: r.get("product_id"),
            sku: r.get("sku"),
            product_name: r.get("product_name"),
            category_id: r.get("category_id"),
            category_name: r.get("category_name"),
            current_qty_base: r.get("current_qty_base"),
            base_unit_symbol: r.get("base_unit_symbol"),
            min_stock_qty: r.get("min_stock_qty"),
            min_stock_unit_symbol: r.get("min_stock_unit_symbol"),
            min_stock_base_threshold: r.get("min_stock_base_threshold"),
            reorder_point_qty: r.get("reorder_point_qty"),
            reorder_point_unit_symbol: r.get("reorder_point_unit_symbol"),
            reorder_point_base_threshold: r.get("reorder_point_base_threshold"),
            alert_level: r.get("alert_level"),
        })
        .collect();

    // 2. Expiring & Expired Batches
    let expiry_days = filter.expiry_days.unwrap_or(30).clamp(0, 36500);
    let include_expired = filter.include_expired.unwrap_or(true);

    let mut qb_exp = QueryBuilder::<Postgres>::new(
        r#"
        SELECT ib.id AS batch_id,
               ib.batch_number,
               ib.product_id,
               p.sku,
               p.name AS product_name,
               c.name AS category_name,
               ib.location_id,
               sl.name AS location_name,
               ib.expiry_date,
               (ib.expiry_date - CURRENT_DATE)::INT AS days_until_expiry,
               CASE WHEN ib.expiry_date < CURRENT_DATE THEN 'EXPIRED' ELSE 'EXPIRING_SOON' END AS expiry_status,
               ib.remaining_qty_base,
               bu.symbol AS base_unit_symbol,
               ROUND(ib.remaining_qty_base * ib.unit_cost_base, 2) AS valuation_at_risk
        FROM inventory_batches ib
        JOIN products p ON p.id = ib.product_id
        JOIN categories c ON c.id = p.category_id
        JOIN storage_locations sl ON sl.id = ib.location_id
        JOIN units bu ON bu.id = p.base_unit_id
        WHERE ib.remaining_qty_base > 0
          AND p.is_active = TRUE
          AND ib.expiry_date IS NOT NULL
          AND ib.expiry_date <= CURRENT_DATE + (
        "#,
    );
    qb_exp.push_bind(expiry_days);
    qb_exp.push(" * INTERVAL '1 day')");

    if !include_expired {
        qb_exp.push(" AND ib.expiry_date >= CURRENT_DATE");
    }
    if let Some(loc_id) = filter.location_id {
        qb_exp.push(" AND ib.location_id = ");
        qb_exp.push_bind(loc_id);
    }
    if let Some(cat_id) = filter.category_id {
        qb_exp.push(" AND p.category_id = ");
        qb_exp.push_bind(cat_id);
    }
    qb_exp.push(" ORDER BY ib.expiry_date ASC, p.name ASC");

    let expiring_batches: Vec<ExpiryBatchRow> = qb_exp
        .build()
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|r| ExpiryBatchRow {
            batch_id: r.get("batch_id"),
            batch_number: r.get("batch_number"),
            product_id: r.get("product_id"),
            sku: r.get("sku"),
            product_name: r.get("product_name"),
            category_name: r.get("category_name"),
            location_id: r.get("location_id"),
            location_name: r.get("location_name"),
            expiry_date: r.get("expiry_date"),
            days_until_expiry: r.get("days_until_expiry"),
            expiry_status: r.get("expiry_status"),
            remaining_qty_base: r.get("remaining_qty_base"),
            base_unit_symbol: r.get("base_unit_symbol"),
            valuation_at_risk: r.get("valuation_at_risk"),
        })
        .collect();

    let critical_count = low_stock_items
        .iter()
        .filter(|i| i.alert_level == "CRITICAL_MIN_STOCK")
        .count();
    let reorder_count = low_stock_items
        .iter()
        .filter(|i| i.alert_level == "REORDER_POINT")
        .count();
    let expired_batch_count = expiring_batches
        .iter()
        .filter(|b| b.expiry_status == "EXPIRED")
        .count();
    let expiring_soon_count = expiring_batches
        .iter()
        .filter(|b| b.expiry_status == "EXPIRING_SOON")
        .count();

    Ok(LowStockExpiryData {
        critical_count,
        reorder_count,
        expired_batch_count,
        expiring_soon_count,
        low_stock_items,
        expiring_batches,
    })
}

pub async fn aging_ar_ap_report(
    pool: &PgPool,
    filter: AgingFilter,
) -> Result<AgingArApData, AppError> {
    let as_of_date: NaiveDate = filter
        .as_of_date
        .unwrap_or_else(|| Utc::now().date_naive());
    let include_paid = filter.include_paid.unwrap_or(false);

    let mut qb_ledgers = QueryBuilder::<Postgres>::new(
        r#"
        SELECT id,
               ledger_number,
               ledger_type,
               reference_type,
               counterparty_name,
               counterparty_contact,
               issue_date,
               due_date,
               total_amount,
               paid_amount,
               remaining_amount,
               status,
               CASE
                   WHEN due_date IS NULL OR due_date >=
        "#,
    );
    qb_ledgers.push_bind(as_of_date);
    qb_ledgers.push(" THEN 0 ELSE (");
    qb_ledgers.push_bind(as_of_date);
    qb_ledgers.push(" - due_date)::INT END AS days_overdue, CASE WHEN due_date IS NULL OR due_date >= ");
    qb_ledgers.push_bind(as_of_date);
    qb_ledgers.push(" THEN 'CURRENT' WHEN (");
    qb_ledgers.push_bind(as_of_date);
    qb_ledgers.push(" - due_date) BETWEEN 1 AND 30 THEN '1_30' WHEN (");
    qb_ledgers.push_bind(as_of_date);
    qb_ledgers.push(" - due_date) BETWEEN 31 AND 60 THEN '31_60' WHEN (");
    qb_ledgers.push_bind(as_of_date);
    qb_ledgers.push(" - due_date) BETWEEN 61 AND 90 THEN '61_90' ELSE 'OVER_90' END AS aging_bucket FROM debt_receivable_ledgers WHERE status <> 'VOID'");

    if !include_paid {
        qb_ledgers.push(" AND status IN ('OPEN', 'PARTIAL') AND remaining_amount > 0");
    }
    if let Some(lt) = non_empty(&filter.ledger_type) {
        let lt_upper = lt.to_uppercase();
        if lt_upper != "ALL" {
            qb_ledgers.push(" AND ledger_type = ");
            qb_ledgers.push_bind(lt_upper);
        }
    }
    if let Some(search) = non_empty(&filter.search) {
        let pat = format!("%{}%", escape_ilike(&search));
        qb_ledgers.push(" AND (ledger_number ILIKE ");
        qb_ledgers.push_bind(pat.clone());
        qb_ledgers.push(" ESCAPE '\\' OR counterparty_name ILIKE ");
        qb_ledgers.push_bind(pat);
        qb_ledgers.push(" ESCAPE '\\')");
    }
    qb_ledgers.push(" ORDER BY days_overdue DESC, due_date ASC NULLS LAST, created_at DESC");

    let all_ledgers: Vec<AgingLedgerRow> = qb_ledgers
        .build()
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|r| AgingLedgerRow {
            id: r.get("id"),
            ledger_number: r.get("ledger_number"),
            ledger_type: r.get("ledger_type"),
            reference_type: r.get("reference_type"),
            counterparty_name: r.get("counterparty_name"),
            counterparty_contact: r.get("counterparty_contact"),
            issue_date: r.get("issue_date"),
            due_date: r.get("due_date"),
            total_amount: r.get("total_amount"),
            paid_amount: r.get("paid_amount"),
            remaining_amount: r.get("remaining_amount"),
            status: r.get("status"),
            days_overdue: r.get("days_overdue"),
            aging_bucket: r.get("aging_bucket"),
        })
        .collect();

    let mut summary = AgingBucketSummary {
        total_outstanding: Decimal::ZERO,
        current_amount: Decimal::ZERO,
        days_1_30: Decimal::ZERO,
        days_31_60: Decimal::ZERO,
        days_61_90: Decimal::ZERO,
        days_over_90: Decimal::ZERO,
        receivable_outstanding: Decimal::ZERO,
        payable_outstanding: Decimal::ZERO,
    };

    for l in &all_ledgers {
        let rem = l.remaining_amount;
        summary.total_outstanding += rem;
        if l.ledger_type == "RECEIVABLE" {
            summary.receivable_outstanding += rem;
        } else if l.ledger_type == "PAYABLE" {
            summary.payable_outstanding += rem;
        }
        match l.aging_bucket.as_str() {
            "CURRENT" => summary.current_amount += rem,
            "1_30" => summary.days_1_30 += rem,
            "31_60" => summary.days_31_60 += rem,
            "61_90" => summary.days_61_90 += rem,
            "OVER_90" => summary.days_over_90 += rem,
            _ => {}
        }
    }

    let ledgers = if let Some(bucket) = non_empty(&filter.aging_bucket) {
        let b_upper = bucket.to_uppercase();
        if b_upper != "ALL" {
            all_ledgers
                .into_iter()
                .filter(|l| l.aging_bucket == b_upper)
                .collect()
        } else {
            all_ledgers
        }
    } else {
        all_ledgers
    };

    // Payment History
    let mut qb_pay = QueryBuilder::<Postgres>::new(
        r#"
        SELECT dp.id AS payment_id,
               dp.payment_number,
               dp.ledger_id,
               dl.ledger_number,
               dl.ledger_type,
               dl.counterparty_name,
               dp.payment_date,
               dp.amount,
               dp.payment_method,
               dp.reference_number,
               dp.notes,
               u.username AS created_by_username
        FROM debt_receivable_payments dp
        JOIN debt_receivable_ledgers dl ON dl.id = dp.ledger_id
        JOIN users u ON u.id = dp.created_by
        WHERE 1=1
        "#,
    );
    if let Some(lt) = non_empty(&filter.ledger_type) {
        let lt_upper = lt.to_uppercase();
        if lt_upper != "ALL" {
            qb_pay.push(" AND dl.ledger_type = ");
            qb_pay.push_bind(lt_upper);
        }
    }
    if let Some(start) = filter.payment_start_date {
        qb_pay.push(" AND dp.payment_date >= ");
        qb_pay.push_bind(start);
    }
    if let Some(end) = filter.payment_end_date {
        qb_pay.push(" AND dp.payment_date <= ");
        qb_pay.push_bind(end);
    }
    if let Some(search) = non_empty(&filter.search) {
        let pat = format!("%{}%", escape_ilike(&search));
        qb_pay.push(" AND (dp.payment_number ILIKE ");
        qb_pay.push_bind(pat.clone());
        qb_pay.push(" ESCAPE '\\' OR dl.ledger_number ILIKE ");
        qb_pay.push_bind(pat.clone());
        qb_pay.push(" ESCAPE '\\' OR dl.counterparty_name ILIKE ");
        qb_pay.push_bind(pat);
        qb_pay.push(" ESCAPE '\\')");
    }
    qb_pay.push(" ORDER BY dp.payment_date DESC, dp.created_at DESC");

    let payment_history = qb_pay
        .build()
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|r| AgingPaymentHistoryRow {
            payment_id: r.get("payment_id"),
            payment_number: r.get("payment_number"),
            ledger_id: r.get("ledger_id"),
            ledger_number: r.get("ledger_number"),
            ledger_type: r.get("ledger_type"),
            counterparty_name: r.get("counterparty_name"),
            payment_date: r.get("payment_date"),
            amount: r.get("amount"),
            payment_method: r.get("payment_method"),
            reference_number: r.get("reference_number"),
            notes: r.get("notes"),
            created_by_username: r.get("created_by_username"),
        })
        .collect();

    Ok(AgingArApData {
        as_of_date,
        summary,
        ledgers,
        payment_history,
    })
}

fn push_audit_filters<'a>(qb: &mut QueryBuilder<'a, Postgres>, filter: &'a AuditTrailFilter) {
    if let Some(start) = filter.start_date {
        qb.push(" AND created_at >= ");
        qb.push_bind(start);
    }
    if let Some(end) = filter.end_date {
        qb.push(" AND created_at <= ");
        qb.push_bind(end);
    }
    if let Some(uid) = filter.user_id {
        qb.push(" AND user_id = ");
        qb.push_bind(uid);
    }
    if let Some(action) = non_empty(&filter.action) {
        let act_upper = action.to_uppercase();
        if act_upper != "ALL" {
            qb.push(" AND UPPER(action) = ");
            qb.push_bind(act_upper);
        }
    }
    if let Some(entity) = non_empty(&filter.entity_name) {
        if !entity.eq_ignore_ascii_case("ALL") {
            qb.push(" AND entity_name = ");
            qb.push_bind(entity);
        }
    }
    if let Some(search) = non_empty(&filter.search) {
        let pat = format!("%{}%", escape_ilike(&search));
        qb.push(" AND (username ILIKE ");
        qb.push_bind(pat.clone());
        qb.push(" ESCAPE '\\' OR action ILIKE ");
        qb.push_bind(pat.clone());
        qb.push(" ESCAPE '\\' OR entity_name ILIKE ");
        qb.push_bind(pat.clone());
        qb.push(" ESCAPE '\\' OR COALESCE(entity_id, '') ILIKE ");
        qb.push_bind(pat);
        qb.push(" ESCAPE '\\')");
    }
}

pub async fn audit_trail_report(
    pool: &PgPool,
    filter: AuditTrailFilter,
) -> Result<AuditTrailData, AppError> {
    let mut qb_count = QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM audit_logs WHERE 1=1");
    push_audit_filters(&mut qb_count, &filter);
    let total_count: i64 = qb_count.build_query_scalar().fetch_one(pool).await?;

    let limit = filter.limit.unwrap_or(200).clamp(1, 1000);
    let offset = filter.offset.unwrap_or(0).max(0);

    let mut qb_rows = QueryBuilder::<Postgres>::new(
        r#"
        SELECT id, user_id, username, action, entity_name, entity_id, old_values, new_values, metadata, created_at
        FROM audit_logs
        WHERE 1=1
        "#,
    );
    push_audit_filters(&mut qb_rows, &filter);
    qb_rows.push(" ORDER BY created_at DESC, id DESC LIMIT ");
    qb_rows.push_bind(limit);
    qb_rows.push(" OFFSET ");
    qb_rows.push_bind(offset);

    let items: Vec<AuditLog> = qb_rows.build_query_as().fetch_all(pool).await?;

    Ok(AuditTrailData { total_count, items })
}

pub async fn get_report_filter_options(pool: &PgPool) -> Result<ReportFilterOptions, AppError> {
    let loc_rows = sqlx::query(
        "SELECT id, name FROM storage_locations WHERE is_active = TRUE ORDER BY is_default_pos DESC, name ASC",
    )
    .fetch_all(pool)
    .await?;
    let locations = loc_rows
        .into_iter()
        .map(|r| FilterOptionItem {
            id: r.get("id"),
            label: r.get("name"),
        })
        .collect();

    let cat_rows =
        sqlx::query("SELECT id, name FROM categories WHERE is_active = TRUE ORDER BY name ASC")
            .fetch_all(pool)
            .await?;
    let categories = cat_rows
        .into_iter()
        .map(|r| FilterOptionItem {
            id: r.get("id"),
            label: r.get("name"),
        })
        .collect();

    let prod_rows = sqlx::query(
        r#"
        SELECT p.id, p.sku, p.name, bu.symbol AS base_unit_symbol
        FROM products p
        JOIN units bu ON bu.id = p.base_unit_id
        WHERE p.is_active = TRUE
        ORDER BY p.name ASC
        "#,
    )
    .fetch_all(pool)
    .await?;
    let products = prod_rows
        .into_iter()
        .map(|r| ProductFilterOption {
            id: r.get("id"),
            sku: r.get("sku"),
            name: r.get("name"),
            base_unit_symbol: r.get("base_unit_symbol"),
        })
        .collect();

    let user_rows = sqlx::query(
        "SELECT id, username, full_name FROM users ORDER BY full_name ASC, username ASC",
    )
    .fetch_all(pool)
    .await?;
    let users = user_rows
        .into_iter()
        .map(|r| UserFilterOption {
            id: r.get("id"),
            username: r.get("username"),
            full_name: r.get("full_name"),
        })
        .collect();

    Ok(ReportFilterOptions {
        locations,
        categories,
        products,
        users,
    })
}

#[allow(dead_code)]
fn _unused_types_marker(_: DateTime<Utc>) {}
