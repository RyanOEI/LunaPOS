use chrono::Utc;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use rust_xlsxwriter::{
    Color, Format, FormatAlign, FormatBorder, Formula, Workbook, Worksheet, XlsxError,
};
use sqlx::PgPool;

use crate::error::AppError;
use crate::models::auth::StoreSettings;
use crate::models::reports::{
    AgingFilter, AuditTrailFilter, LowStockExpiryFilter, ReportFilter, StockCardFilter,
};
use crate::services::report_service::{
    aging_ar_ap_report, audit_trail_report, gross_profit_report, inventory_valuation_report,
    low_stock_expiry_report, sales_report, stock_card_report,
};

fn map_xlsx(err: XlsxError) -> AppError {
    AppError::Other(format!("Excel generation error: {}", err))
}

fn col_letter(col: u16) -> String {
    let mut n = col + 1;
    let mut s = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        s.push((b'A' + rem as u8) as char);
        n = (n - 1) / 26;
    }
    s.chars().rev().collect()
}

fn dec_f64(d: Decimal) -> f64 {
    d.to_f64().unwrap_or(0.0)
}

fn truncate_to_excel_cell_limit(s: &str) -> String {
    const MAX_CELL_CHARS: usize = 32_750;
    const SUFFIX: &str = "...[truncated]";
    if s.len() <= MAX_CELL_CHARS {
        return s.to_string();
    }
    if s.char_indices().nth(MAX_CELL_CHARS).is_none() {
        return s.to_string();
    }
    let keep_chars = MAX_CELL_CHARS - SUFFIX.chars().count();
    let (byte_idx, _) = s
        .char_indices()
        .nth(keep_chars)
        .expect("string exceeded MAX_CELL_CHARS so keep_chars index must exist");
    format!("{}{}", &s[..byte_idx], SUFFIX)
}

struct SheetStyles {
    banner: Format,
    subtitle: Format,
    kpi_label: Format,
    kpi_money: Format,
    kpi_num: Format,
    kpi_pct: Format,
    header: Format,
    text: Format,
    text_wrap: Format,
    money: Format,
    qty: Format,
    int_fmt: Format,
    pct: Format,
    total_label: Format,
    total_money: Format,
    total_qty: Format,
    total_int: Format,
    total_pct: Format,
}

impl SheetStyles {
    fn new(currency_code: &str) -> Self {
        let money_fmt_str = if currency_code.eq_ignore_ascii_case("IDR") {
            "\"Rp \"#,##0.00"
        } else {
            "#,##0.00"
        };

        Self {
            banner: Format::new()
                .set_bold()
                .set_font_size(14)
                .set_font_color(Color::White)
                .set_background_color(Color::RGB(0x1E293B))
                .set_align(FormatAlign::VerticalCenter),
            subtitle: Format::new()
                .set_italic()
                .set_font_size(10)
                .set_font_color(Color::RGB(0x475569)),
            kpi_label: Format::new()
                .set_bold()
                .set_background_color(Color::RGB(0xF8FAFC))
                .set_border(FormatBorder::Thin),
            kpi_money: Format::new()
                .set_bold()
                .set_num_format(money_fmt_str)
                .set_background_color(Color::RGB(0xF8FAFC))
                .set_border(FormatBorder::Thin),
            kpi_num: Format::new()
                .set_bold()
                .set_num_format("#,##0.####")
                .set_background_color(Color::RGB(0xF8FAFC))
                .set_border(FormatBorder::Thin),
            kpi_pct: Format::new()
                .set_bold()
                .set_num_format("0.00\"%\"")
                .set_background_color(Color::RGB(0xF8FAFC))
                .set_border(FormatBorder::Thin),
            header: Format::new()
                .set_bold()
                .set_background_color(Color::RGB(0xE2E8F0))
                .set_border(FormatBorder::Thin)
                .set_align(FormatAlign::Center)
                .set_align(FormatAlign::VerticalCenter),
            text: Format::new().set_border(FormatBorder::Thin),
            text_wrap: Format::new()
                .set_border(FormatBorder::Thin)
                .set_text_wrap(),
            money: Format::new()
                .set_num_format(money_fmt_str)
                .set_border(FormatBorder::Thin),
            qty: Format::new()
                .set_num_format("#,##0.####")
                .set_border(FormatBorder::Thin),
            int_fmt: Format::new()
                .set_num_format("#,##0")
                .set_border(FormatBorder::Thin),
            pct: Format::new()
                .set_num_format("0.00\"%\"")
                .set_border(FormatBorder::Thin),
            total_label: Format::new()
                .set_bold()
                .set_background_color(Color::RGB(0xF1F5F9))
                .set_border(FormatBorder::Thin)
                .set_border_top(FormatBorder::Thin)
                .set_border_bottom(FormatBorder::Double),
            total_money: Format::new()
                .set_bold()
                .set_num_format(money_fmt_str)
                .set_background_color(Color::RGB(0xF1F5F9))
                .set_border(FormatBorder::Thin)
                .set_border_top(FormatBorder::Thin)
                .set_border_bottom(FormatBorder::Double),
            total_qty: Format::new()
                .set_bold()
                .set_num_format("#,##0.####")
                .set_background_color(Color::RGB(0xF1F5F9))
                .set_border(FormatBorder::Thin)
                .set_border_top(FormatBorder::Thin)
                .set_border_bottom(FormatBorder::Double),
            total_int: Format::new()
                .set_bold()
                .set_num_format("#,##0")
                .set_background_color(Color::RGB(0xF1F5F9))
                .set_border(FormatBorder::Thin)
                .set_border_top(FormatBorder::Thin)
                .set_border_bottom(FormatBorder::Double),
            total_pct: Format::new()
                .set_bold()
                .set_num_format("0.00\"%\"")
                .set_background_color(Color::RGB(0xF1F5F9))
                .set_border(FormatBorder::Thin)
                .set_border_top(FormatBorder::Thin)
                .set_border_bottom(FormatBorder::Double),
        }
    }
}

fn write_banner(
    ws: &mut Worksheet,
    styles: &SheetStyles,
    store_name: &str,
    report_title: &str,
    last_col: u16,
) -> Result<(), AppError> {
    ws.set_row_height(0, 26).map_err(map_xlsx)?;
    let banner_text = format!("{} — {}", store_name, report_title);
    if last_col > 0 {
        ws.merge_range(0, 0, 0, last_col, &banner_text, &styles.banner)
            .map_err(map_xlsx)?;
    } else {
        ws.write_string_with_format(0, 0, &banner_text, &styles.banner)
            .map_err(map_xlsx)?;
    }
    let ts = format!(
        "Generated: {} UTC",
        Utc::now().format("%Y-%m-%d %H:%M:%S")
    );
    ws.write_string_with_format(1, 0, &ts, &styles.subtitle)
        .map_err(map_xlsx)?;
    Ok(())
}

fn write_headers(
    ws: &mut Worksheet,
    styles: &SheetStyles,
    row: u32,
    headers: &[&str],
) -> Result<(), AppError> {
    ws.set_row_height(row, 22).map_err(map_xlsx)?;
    for (c, h) in headers.iter().enumerate() {
        ws.write_string_with_format(row, c as u16, *h, &styles.header)
            .map_err(map_xlsx)?;
    }
    Ok(())
}

fn write_sum_formula(
    ws: &mut Worksheet,
    total_row: u32,
    col: u16,
    first_data_row_0idx: u32,
    last_data_row_0idx: u32,
    fmt: &Format,
) -> Result<(), AppError> {
    let cl = col_letter(col);
    let formula_str = format!(
        "=SUM({}{}:{}{})",
        cl,
        first_data_row_0idx + 1,
        cl,
        last_data_row_0idx + 1
    );
    ws.write_formula_with_format(total_row, col, Formula::new(formula_str), fmt)
        .map_err(map_xlsx)?;
    Ok(())
}

pub async fn export_report_excel(
    pool: &PgPool,
    report_type: &str,
    filter: serde_json::Value,
) -> Result<Vec<u8>, AppError> {
    let settings: Option<StoreSettings> =
        sqlx::query_as::<_, StoreSettings>("SELECT * FROM store_settings LIMIT 1")
            .fetch_optional(pool)
            .await?;

    let store_name = settings
        .as_ref()
        .map(|s| s.store_name.as_str())
        .unwrap_or("LunaPOS Store");
    let currency_code = settings
        .as_ref()
        .map(|s| s.currency_code.as_str())
        .unwrap_or("IDR");

    let styles = SheetStyles::new(currency_code);
    let mut workbook = Workbook::new();
    let rtype = report_type.trim().to_uppercase();

    match rtype.as_str() {
        "SALES" => {
            let f: ReportFilter = serde_json::from_value(filter)
                .map_err(|e| AppError::Validation(format!("Invalid ReportFilter: {}", e)))?;
            let active_pm_filter = f
                .payment_method
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"))
                .map(|s| s.to_uppercase());
            let data = sales_report(pool, f).await?;

            // Sheet 1: Sales Summary & Invoices
            {
                let ws = workbook.add_worksheet();
                ws.set_name("Sales Summary").map_err(map_xlsx)?;
                write_banner(ws, &styles, store_name, "Laporan Penjualan (Sales Report)", 11)?;

                if let Some(ref pm) = active_pm_filter {
                    let note = format!(
                        "Filter Metode Bayar: {} — KPI & tabel faktur menampilkan total penuh faktur yang memuat {}; sheet 'By Payment Method' menampilkan nominal khusus leg {}.",
                        pm, pm, pm
                    );
                    ws.write_string_with_format(2, 0, &note, &styles.subtitle)
                        .map_err(map_xlsx)?;
                }

                // KPI summary rows (row 3)
                ws.write_string_with_format(3, 0, "Total Transaksi", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 1, data.total_sales_count as f64, &styles.kpi_num).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 2, "Omzet Kotor", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 3, dec_f64(data.total_gross_sales), &styles.kpi_money).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 4, "Total Diskon", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 5, dec_f64(data.total_discount), &styles.kpi_money).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 6, "Penjualan Bersih", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 7, dec_f64(data.total_net_sales), &styles.kpi_money).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 8, "Total Pajak", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 9, dec_f64(data.total_tax), &styles.kpi_money).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 10, "Grand Total", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 11, dec_f64(data.total_grand_sales), &styles.kpi_money).map_err(map_xlsx)?;

                let header_row = 5u32;
                write_headers(
                    ws,
                    &styles,
                    header_row,
                    &[
                        "No. Faktur",
                        "Tanggal",
                        "Lokasi",
                        "Kasir",
                        "Pelanggan",
                        "Subtotal",
                        "Diskon",
                        "Penjualan Bersih",
                        "Pajak",
                        "Grand Total",
                        "Status Bayar",
                        "Metode",
                    ],
                )?;

                let first_data = header_row + 1;
                let mut row = first_data;
                for item in &data.items {
                    ws.write_string_with_format(row, 0, &item.invoice_number, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, &item.sale_date.format("%Y-%m-%d %H:%M").to_string(), &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, &item.location_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 3, &item.cashier_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 4, item.customer_name.as_deref().unwrap_or("-"), &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 5, dec_f64(item.subtotal), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 6, dec_f64(item.discount_amount), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 7, dec_f64(item.net_sales), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 8, dec_f64(item.tax_amount), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 9, dec_f64(item.grand_total), &styles.money).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 10, &item.payment_status, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 11, &item.payment_methods.join(", "), &styles.text).map_err(map_xlsx)?;
                    row += 1;
                }

                if !data.items.is_empty() {
                    let last_data = row - 1;
                    ws.write_string_with_format(row, 0, "TOTAL", &styles.total_label).map_err(map_xlsx)?;
                    for c in 1..=4 {
                        ws.write_string_with_format(row, c, "", &styles.total_label).map_err(map_xlsx)?;
                    }
                    for c in 5..=9 {
                        write_sum_formula(ws, row, c, first_data, last_data, &styles.total_money)?;
                    }
                    ws.write_string_with_format(row, 10, "", &styles.total_label).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 11, "", &styles.total_label).map_err(map_xlsx)?;
                }
                ws.autofit();
            }

            // Sheet 2: By Product
            {
                let ws = workbook.add_worksheet();
                ws.set_name("By Product").map_err(map_xlsx)?;
                write_banner(ws, &styles, store_name, "Penjualan Per Produk", 8)?;
                let header_row = 3u32;
                write_headers(
                    ws,
                    &styles,
                    header_row,
                    &[
                        "SKU",
                        "Nama Produk",
                        "Kategori",
                        "Qty Terjual",
                        "Satuan",
                        "Omzet Kotor",
                        "Diskon Item",
                        "Penjualan Bersih",
                        "Jml Transaksi",
                    ],
                )?;
                let first_data = header_row + 1;
                let mut row = first_data;
                for p in &data.by_product {
                    ws.write_string_with_format(row, 0, &p.sku, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, &p.product_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, &p.category_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 3, dec_f64(p.qty_base_sold), &styles.qty).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 4, &p.base_unit_symbol, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 5, dec_f64(p.gross_sales), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 6, dec_f64(p.item_discount), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 7, dec_f64(p.net_sales), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 8, p.transaction_count as f64, &styles.int_fmt).map_err(map_xlsx)?;
                    row += 1;
                }
                if !data.by_product.is_empty() {
                    let last_data = row - 1;
                    ws.write_string_with_format(row, 0, "TOTAL", &styles.total_label).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, "", &styles.total_label).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, "", &styles.total_label).map_err(map_xlsx)?;
                    write_sum_formula(ws, row, 3, first_data, last_data, &styles.total_qty)?;
                    ws.write_string_with_format(row, 4, "", &styles.total_label).map_err(map_xlsx)?;
                    write_sum_formula(ws, row, 5, first_data, last_data, &styles.total_money)?;
                    write_sum_formula(ws, row, 6, first_data, last_data, &styles.total_money)?;
                    write_sum_formula(ws, row, 7, first_data, last_data, &styles.total_money)?;
                    write_sum_formula(ws, row, 8, first_data, last_data, &styles.total_int)?;
                }
                ws.autofit();
            }

            // Sheet 3: By Payment Method
            {
                let ws = workbook.add_worksheet();
                ws.set_name("By Payment Method").map_err(map_xlsx)?;
                write_banner(ws, &styles, store_name, "Penjualan Per Metode Pembayaran", 2)?;
                if let Some(ref pm) = active_pm_filter {
                    let note = format!(
                        "Filter Metode Bayar: {} (hanya menampilkan nominal leg {} setelah potongan kembalian tunai).",
                        pm, pm
                    );
                    ws.write_string_with_format(2, 0, &note, &styles.subtitle)
                        .map_err(map_xlsx)?;
                }
                let header_row = 3u32;
                write_headers(ws, &styles, header_row, &["Metode Pembayaran", "Jumlah Pembayaran", "Total Nominal"])?;
                let first_data = header_row + 1;
                let mut row = first_data;
                for pm in &data.by_payment_method {
                    ws.write_string_with_format(row, 0, &pm.payment_method, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 1, pm.payment_count as f64, &styles.int_fmt).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 2, dec_f64(pm.total_amount), &styles.money).map_err(map_xlsx)?;
                    row += 1;
                }
                if !data.by_payment_method.is_empty() {
                    let last_data = row - 1;
                    ws.write_string_with_format(row, 0, "TOTAL", &styles.total_label).map_err(map_xlsx)?;
                    write_sum_formula(ws, row, 1, first_data, last_data, &styles.total_int)?;
                    write_sum_formula(ws, row, 2, first_data, last_data, &styles.total_money)?;
                }
                ws.autofit();
            }
        }
        "GROSS_PROFIT" => {
            let f: ReportFilter = serde_json::from_value(filter)
                .map_err(|e| AppError::Validation(format!("Invalid ReportFilter: {}", e)))?;
            let data = gross_profit_report(pool, f).await?;

            // Sheet 1: Product P&L
            {
                let ws = workbook.add_worksheet();
                ws.set_name("Gross Profit & Loss").map_err(map_xlsx)?;
                write_banner(ws, &styles, store_name, "Laporan Laba Rugi Kotor (FIFO COGS)", 8)?;

                ws.write_string_with_format(3, 0, "Penjualan Bersih", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 1, dec_f64(data.total_net_sales), &styles.kpi_money).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 2, "Total HPP FIFO", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 3, dec_f64(data.total_cogs), &styles.kpi_money).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 4, "Laba Kotor", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 5, dec_f64(data.gross_profit), &styles.kpi_money).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 6, "Margin Kotor", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 7, dec_f64(data.gross_margin_percent), &styles.kpi_pct).map_err(map_xlsx)?;

                let header_row = 5u32;
                write_headers(
                    ws,
                    &styles,
                    header_row,
                    &[
                        "SKU",
                        "Nama Produk",
                        "Kategori",
                        "Qty Terjual",
                        "Satuan",
                        "Penjualan Bersih",
                        "HPP FIFO",
                        "Laba Kotor",
                        "Margin %",
                    ],
                )?;

                let first_data = header_row + 1;
                let mut row = first_data;
                for p in &data.by_product {
                    ws.write_string_with_format(row, 0, &p.sku, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, &p.product_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, &p.category_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 3, dec_f64(p.qty_base_sold), &styles.qty).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 4, &p.base_unit_symbol, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 5, dec_f64(p.net_sales), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 6, dec_f64(p.cogs_fifo), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 7, dec_f64(p.gross_profit), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 8, dec_f64(p.gross_margin_percent), &styles.pct).map_err(map_xlsx)?;
                    row += 1;
                }

                if !data.by_product.is_empty() {
                    let last_data = row - 1;
                    ws.write_string_with_format(row, 0, "TOTAL", &styles.total_label).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, "", &styles.total_label).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, "", &styles.total_label).map_err(map_xlsx)?;
                    write_sum_formula(ws, row, 3, first_data, last_data, &styles.total_qty)?;
                    ws.write_string_with_format(row, 4, "", &styles.total_label).map_err(map_xlsx)?;
                    write_sum_formula(ws, row, 5, first_data, last_data, &styles.total_money)?;
                    write_sum_formula(ws, row, 6, first_data, last_data, &styles.total_money)?;
                    write_sum_formula(ws, row, 7, first_data, last_data, &styles.total_money)?;
                    let r1 = row + 1;
                    ws.write_formula_with_format(
                        row,
                        8,
                        Formula::new(format!("=IF(F{r1}>0,H{r1}/F{r1}*100,0)")),
                        &styles.total_pct,
                    )
                    .map_err(map_xlsx)?;
                }
                ws.autofit();
            }

            // Sheet 2: By Invoice
            {
                let ws = workbook.add_worksheet();
                ws.set_name("By Invoice").map_err(map_xlsx)?;
                write_banner(ws, &styles, store_name, "Laba Rugi Kotor Per Faktur", 6)?;
                let header_row = 3u32;
                write_headers(
                    ws,
                    &styles,
                    header_row,
                    &[
                        "No. Faktur",
                        "Tanggal",
                        "Kasir",
                        "Penjualan Bersih",
                        "HPP FIFO",
                        "Laba Kotor",
                        "Margin %",
                    ],
                )?;
                let first_data = header_row + 1;
                let mut row = first_data;
                for inv in &data.by_invoice {
                    ws.write_string_with_format(row, 0, &inv.invoice_number, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, &inv.sale_date.format("%Y-%m-%d %H:%M").to_string(), &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, &inv.cashier_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 3, dec_f64(inv.net_sales), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 4, dec_f64(inv.cogs_fifo), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 5, dec_f64(inv.gross_profit), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 6, dec_f64(inv.gross_margin_percent), &styles.pct).map_err(map_xlsx)?;
                    row += 1;
                }
                if !data.by_invoice.is_empty() {
                    let last_data = row - 1;
                    ws.write_string_with_format(row, 0, "TOTAL", &styles.total_label).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, "", &styles.total_label).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, "", &styles.total_label).map_err(map_xlsx)?;
                    write_sum_formula(ws, row, 3, first_data, last_data, &styles.total_money)?;
                    write_sum_formula(ws, row, 4, first_data, last_data, &styles.total_money)?;
                    write_sum_formula(ws, row, 5, first_data, last_data, &styles.total_money)?;
                    let r1 = row + 1;
                    ws.write_formula_with_format(
                        row,
                        6,
                        Formula::new(format!("=IF(D{r1}>0,F{r1}/D{r1}*100,0)")),
                        &styles.total_pct,
                    )
                    .map_err(map_xlsx)?;
                }
                ws.autofit();
            }
        }
        "INVENTORY_VALUATION" => {
            let f: ReportFilter = serde_json::from_value(filter)
                .map_err(|e| AppError::Validation(format!("Invalid ReportFilter: {}", e)))?;
            let data = inventory_valuation_report(pool, f).await?;

            // Sheet 1: Batch Valuation
            {
                let ws = workbook.add_worksheet();
                ws.set_name("Inventory Valuation").map_err(map_xlsx)?;
                write_banner(ws, &styles, store_name, "Laporan Valuasi Persediaan (Inventory Valuation)", 10)?;

                ws.write_string_with_format(3, 0, "Total SKU Aktif", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 1, data.total_items as f64, &styles.kpi_num).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 2, "Total Qty (Base)", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 3, dec_f64(data.total_qty_base), &styles.kpi_num).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 4, "Total Valuasi", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 5, dec_f64(data.total_valuation), &styles.kpi_money).map_err(map_xlsx)?;

                let header_row = 5u32;
                write_headers(
                    ws,
                    &styles,
                    header_row,
                    &[
                        "Lokasi",
                        "Kategori",
                        "SKU",
                        "Nama Produk",
                        "No. Batch",
                        "Tgl Masuk",
                        "Kadaluarsa",
                        "Sisa Qty (Base)",
                        "Satuan",
                        "Harga Pokok / Base",
                        "Total Nilai",
                    ],
                )?;

                let first_data = header_row + 1;
                let mut row = first_data;
                for item in &data.items {
                    ws.write_string_with_format(row, 0, &item.location_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, &item.category_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, &item.sku, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 3, &item.product_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 4, &item.batch_number, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 5, &item.received_at.format("%Y-%m-%d").to_string(), &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(
                        row,
                        6,
                        &item.expiry_date.map(|d| d.to_string()).unwrap_or_else(|| "-".to_string()),
                        &styles.text,
                    )
                    .map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 7, dec_f64(item.remaining_qty_base), &styles.qty).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 8, &item.base_unit_symbol, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 9, dec_f64(item.unit_cost_base), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 10, dec_f64(item.total_value), &styles.money).map_err(map_xlsx)?;
                    row += 1;
                }
                if !data.items.is_empty() {
                    let last_data = row - 1;
                    ws.write_string_with_format(row, 0, "TOTAL", &styles.total_label).map_err(map_xlsx)?;
                    for c in 1..=6 {
                        ws.write_string_with_format(row, c, "", &styles.total_label).map_err(map_xlsx)?;
                    }
                    write_sum_formula(ws, row, 7, first_data, last_data, &styles.total_qty)?;
                    ws.write_string_with_format(row, 8, "", &styles.total_label).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 9, "", &styles.total_label).map_err(map_xlsx)?;
                    write_sum_formula(ws, row, 10, first_data, last_data, &styles.total_money)?;
                }
                ws.autofit();
            }

            // Sheet 2: By Location
            {
                let ws = workbook.add_worksheet();
                ws.set_name("By Location").map_err(map_xlsx)?;
                write_banner(ws, &styles, store_name, "Valuasi Persediaan Per Lokasi", 3)?;
                let header_row = 3u32;
                write_headers(ws, &styles, header_row, &["Lokasi", "Jumlah SKU", "Total Qty (Base)", "Total Nilai"])?;
                let first_data = header_row + 1;
                let mut row = first_data;
                for l in &data.by_location {
                    ws.write_string_with_format(row, 0, &l.location_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 1, l.product_count as f64, &styles.int_fmt).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 2, dec_f64(l.total_qty_base), &styles.qty).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 3, dec_f64(l.total_valuation), &styles.money).map_err(map_xlsx)?;
                    row += 1;
                }
                if !data.by_location.is_empty() {
                    let last_data = row - 1;
                    ws.write_string_with_format(row, 0, "TOTAL", &styles.total_label).map_err(map_xlsx)?;
                    write_sum_formula(ws, row, 1, first_data, last_data, &styles.total_int)?;
                    write_sum_formula(ws, row, 2, first_data, last_data, &styles.total_qty)?;
                    write_sum_formula(ws, row, 3, first_data, last_data, &styles.total_money)?;
                }
                ws.autofit();
            }
        }
        "STOCK_CARD" => {
            let f: StockCardFilter = serde_json::from_value(filter).map_err(|e| {
                AppError::Validation(format!("Invalid StockCardFilter (product_id required): {}", e))
            })?;
            let data = stock_card_report(pool, f).await?;

            let ws = workbook.add_worksheet();
            ws.set_name("Stock Card").map_err(map_xlsx)?;
            write_banner(
                ws,
                &styles,
                store_name,
                &format!("Kartu Stok — {} ({})", data.product_name, data.sku),
                11,
            )?;

            ws.write_string_with_format(3, 0, "Saldo Awal", &styles.kpi_label).map_err(map_xlsx)?;
            ws.write_number_with_format(3, 1, dec_f64(data.opening_balance), &styles.kpi_num).map_err(map_xlsx)?;
            ws.write_string_with_format(3, 2, "Total Masuk", &styles.kpi_label).map_err(map_xlsx)?;
            ws.write_number_with_format(3, 3, dec_f64(data.total_in), &styles.kpi_num).map_err(map_xlsx)?;
            ws.write_string_with_format(3, 4, "Total Keluar", &styles.kpi_label).map_err(map_xlsx)?;
            ws.write_number_with_format(3, 5, dec_f64(data.total_out), &styles.kpi_num).map_err(map_xlsx)?;
            ws.write_string_with_format(3, 6, "Saldo Akhir", &styles.kpi_label).map_err(map_xlsx)?;
            ws.write_number_with_format(3, 7, dec_f64(data.closing_balance), &styles.kpi_num).map_err(map_xlsx)?;

            let header_row = 5u32;
            write_headers(
                ws,
                &styles,
                header_row,
                &[
                    "Tanggal",
                    "Tipe Mutasi",
                    "Lokasi",
                    "No. Batch",
                    "Referensi",
                    "No. Dokumen",
                    "Masuk (Base)",
                    "Keluar (Base)",
                    "Saldo (Base)",
                    "Satuan",
                    "Harga Pokok",
                    "User",
                ],
            )?;

            let first_data = header_row + 1;
            let mut row = first_data;
            for m in &data.movements {
                ws.write_string_with_format(row, 0, &m.date.format("%Y-%m-%d %H:%M").to_string(), &styles.text).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 1, &m.movement_type, &styles.text).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 2, &m.location_name, &styles.text).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 3, &m.batch_number, &styles.text).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 4, &m.reference_type, &styles.text).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 5, &m.reference_number, &styles.text).map_err(map_xlsx)?;
                ws.write_number_with_format(row, 6, dec_f64(m.qty_in), &styles.qty).map_err(map_xlsx)?;
                ws.write_number_with_format(row, 7, dec_f64(m.qty_out), &styles.qty).map_err(map_xlsx)?;
                ws.write_number_with_format(row, 8, dec_f64(m.balance), &styles.qty).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 9, &m.unit_symbol, &styles.text).map_err(map_xlsx)?;
                ws.write_number_with_format(row, 10, dec_f64(m.unit_cost_base), &styles.money).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 11, &m.created_by_username, &styles.text).map_err(map_xlsx)?;
                row += 1;
            }
            if !data.movements.is_empty() {
                let last_data = row - 1;
                ws.write_string_with_format(row, 0, "TOTAL MUTASI", &styles.total_label).map_err(map_xlsx)?;
                for c in 1..=5 {
                    ws.write_string_with_format(row, c, "", &styles.total_label).map_err(map_xlsx)?;
                }
                write_sum_formula(ws, row, 6, first_data, last_data, &styles.total_qty)?;
                write_sum_formula(ws, row, 7, first_data, last_data, &styles.total_qty)?;
                ws.write_number_with_format(row, 8, dec_f64(data.closing_balance), &styles.total_qty).map_err(map_xlsx)?;
                for c in 9..=11 {
                    ws.write_string_with_format(row, c, "", &styles.total_label).map_err(map_xlsx)?;
                }
            }
            ws.autofit();
        }
        "LOW_STOCK_EXPIRY" => {
            let f: LowStockExpiryFilter = serde_json::from_value(filter).map_err(|e| {
                AppError::Validation(format!("Invalid LowStockExpiryFilter: {}", e))
            })?;
            let data = low_stock_expiry_report(pool, f).await?;

            // Sheet 1: Low Stock Alerts
            {
                let ws = workbook.add_worksheet();
                ws.set_name("Low Stock Alerts").map_err(map_xlsx)?;
                write_banner(ws, &styles, store_name, "Peringatan Stok Menipis (Low Stock Alerts)", 7)?;
                let header_row = 3u32;
                write_headers(
                    ws,
                    &styles,
                    header_row,
                    &[
                        "SKU",
                        "Nama Produk",
                        "Kategori",
                        "Stok Saat Ini (Base)",
                        "Satuan",
                        "Batas Min (Base)",
                        "Titik Reorder (Base)",
                        "Level Alert",
                    ],
                )?;
                let first_data = header_row + 1;
                let mut row = first_data;
                for item in &data.low_stock_items {
                    ws.write_string_with_format(row, 0, &item.sku, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, &item.product_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, &item.category_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 3, dec_f64(item.current_qty_base), &styles.qty).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 4, &item.base_unit_symbol, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 5, dec_f64(item.min_stock_base_threshold), &styles.qty).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 6, dec_f64(item.reorder_point_base_threshold), &styles.qty).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 7, &item.alert_level, &styles.text).map_err(map_xlsx)?;
                    row += 1;
                }
                if !data.low_stock_items.is_empty() {
                    let last_data = row - 1;
                    ws.write_string_with_format(row, 0, "TOTAL", &styles.total_label).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, "", &styles.total_label).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, "", &styles.total_label).map_err(map_xlsx)?;
                    write_sum_formula(ws, row, 3, first_data, last_data, &styles.total_qty)?;
                    for c in 4..=7 {
                        ws.write_string_with_format(row, c, "", &styles.total_label).map_err(map_xlsx)?;
                    }
                }
                ws.autofit();
            }

            // Sheet 2: Expiring Batches
            {
                let ws = workbook.add_worksheet();
                ws.set_name("Expiring Batches").map_err(map_xlsx)?;
                write_banner(ws, &styles, store_name, "Batch Mendekati / Lewat Kadaluarsa", 9)?;
                let header_row = 3u32;
                write_headers(
                    ws,
                    &styles,
                    header_row,
                    &[
                        "No. Batch",
                        "SKU",
                        "Nama Produk",
                        "Kategori",
                        "Lokasi",
                        "Tgl Kadaluarsa",
                        "Sisa Hari",
                        "Status",
                        "Sisa Qty (Base)",
                        "Nilai Berisiko",
                    ],
                )?;
                let first_data = header_row + 1;
                let mut row = first_data;
                for b in &data.expiring_batches {
                    ws.write_string_with_format(row, 0, &b.batch_number, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, &b.sku, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, &b.product_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 3, &b.category_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 4, &b.location_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 5, &b.expiry_date.to_string(), &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 6, b.days_until_expiry as f64, &styles.int_fmt).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 7, &b.expiry_status, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 8, dec_f64(b.remaining_qty_base), &styles.qty).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 9, dec_f64(b.valuation_at_risk), &styles.money).map_err(map_xlsx)?;
                    row += 1;
                }
                if !data.expiring_batches.is_empty() {
                    let last_data = row - 1;
                    ws.write_string_with_format(row, 0, "TOTAL", &styles.total_label).map_err(map_xlsx)?;
                    for c in 1..=7 {
                        ws.write_string_with_format(row, c, "", &styles.total_label).map_err(map_xlsx)?;
                    }
                    write_sum_formula(ws, row, 8, first_data, last_data, &styles.total_qty)?;
                    write_sum_formula(ws, row, 9, first_data, last_data, &styles.total_money)?;
                }
                ws.autofit();
            }
        }
        "AGING_AR_AP" => {
            let f: AgingFilter = serde_json::from_value(filter)
                .map_err(|e| AppError::Validation(format!("Invalid AgingFilter: {}", e)))?;
            let data = aging_ar_ap_report(pool, f).await?;

            // Sheet 1: Aging Ledgers
            {
                let ws = workbook.add_worksheet();
                ws.set_name("Aging Summary & Ledgers").map_err(map_xlsx)?;
                write_banner(
                    ws,
                    &styles,
                    store_name,
                    &format!("Laporan Umur Hutang/Piutang (Per {})", data.as_of_date),
                    11,
                )?;

                ws.write_string_with_format(3, 0, "Total Outstanding", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 1, dec_f64(data.summary.total_outstanding), &styles.kpi_money).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 2, "Current", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 3, dec_f64(data.summary.current_amount), &styles.kpi_money).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 4, "1-30 Hari", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 5, dec_f64(data.summary.days_1_30), &styles.kpi_money).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 6, "31-60 Hari", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 7, dec_f64(data.summary.days_31_60), &styles.kpi_money).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 8, "61-90 Hari", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 9, dec_f64(data.summary.days_61_90), &styles.kpi_money).map_err(map_xlsx)?;
                ws.write_string_with_format(3, 10, "> 90 Hari", &styles.kpi_label).map_err(map_xlsx)?;
                ws.write_number_with_format(3, 11, dec_f64(data.summary.days_over_90), &styles.kpi_money).map_err(map_xlsx)?;

                let header_row = 5u32;
                write_headers(
                    ws,
                    &styles,
                    header_row,
                    &[
                        "No. Ledger",
                        "Jenis",
                        "Referensi",
                        "Pihak (Counterparty)",
                        "Tgl Terbit",
                        "Jatuh Tempo",
                        "Hari Lewat",
                        "Bucket",
                        "Total Tagihan",
                        "Terbayar",
                        "Sisa Tagihan",
                        "Status",
                    ],
                )?;

                let first_data = header_row + 1;
                let mut row = first_data;
                for l in &data.ledgers {
                    ws.write_string_with_format(row, 0, &l.ledger_number, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, &l.ledger_type, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, &l.reference_type, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 3, &l.counterparty_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 4, &l.issue_date.to_string(), &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(
                        row,
                        5,
                        &l.due_date.map(|d| d.to_string()).unwrap_or_else(|| "-".to_string()),
                        &styles.text,
                    )
                    .map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 6, l.days_overdue as f64, &styles.int_fmt).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 7, &l.aging_bucket, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 8, dec_f64(l.total_amount), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 9, dec_f64(l.paid_amount), &styles.money).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 10, dec_f64(l.remaining_amount), &styles.money).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 11, &l.status, &styles.text).map_err(map_xlsx)?;
                    row += 1;
                }
                if !data.ledgers.is_empty() {
                    let last_data = row - 1;
                    ws.write_string_with_format(row, 0, "TOTAL", &styles.total_label).map_err(map_xlsx)?;
                    for c in 1..=7 {
                        ws.write_string_with_format(row, c, "", &styles.total_label).map_err(map_xlsx)?;
                    }
                    write_sum_formula(ws, row, 8, first_data, last_data, &styles.total_money)?;
                    write_sum_formula(ws, row, 9, first_data, last_data, &styles.total_money)?;
                    write_sum_formula(ws, row, 10, first_data, last_data, &styles.total_money)?;
                    ws.write_string_with_format(row, 11, "", &styles.total_label).map_err(map_xlsx)?;
                }
                ws.autofit();
            }

            // Sheet 2: Payment History
            {
                let ws = workbook.add_worksheet();
                ws.set_name("Payment History").map_err(map_xlsx)?;
                write_banner(ws, &styles, store_name, "Riwayat Pembayaran Hutang/Piutang", 8)?;
                let header_row = 3u32;
                write_headers(
                    ws,
                    &styles,
                    header_row,
                    &[
                        "No. Bayar",
                        "No. Ledger",
                        "Jenis",
                        "Pihak",
                        "Tgl Bayar",
                        "Metode",
                        "Nominal",
                        "Referensi",
                        "User",
                    ],
                )?;
                let first_data = header_row + 1;
                let mut row = first_data;
                for p in &data.payment_history {
                    ws.write_string_with_format(row, 0, &p.payment_number, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 1, &p.ledger_number, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 2, &p.ledger_type, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 3, &p.counterparty_name, &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 4, &p.payment_date.format("%Y-%m-%d %H:%M").to_string(), &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 5, &p.payment_method, &styles.text).map_err(map_xlsx)?;
                    ws.write_number_with_format(row, 6, dec_f64(p.amount), &styles.money).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 7, p.reference_number.as_deref().unwrap_or("-"), &styles.text).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 8, &p.created_by_username, &styles.text).map_err(map_xlsx)?;
                    row += 1;
                }
                if !data.payment_history.is_empty() {
                    let last_data = row - 1;
                    ws.write_string_with_format(row, 0, "TOTAL", &styles.total_label).map_err(map_xlsx)?;
                    for c in 1..=5 {
                        ws.write_string_with_format(row, c, "", &styles.total_label).map_err(map_xlsx)?;
                    }
                    write_sum_formula(ws, row, 6, first_data, last_data, &styles.total_money)?;
                    ws.write_string_with_format(row, 7, "", &styles.total_label).map_err(map_xlsx)?;
                    ws.write_string_with_format(row, 8, "", &styles.total_label).map_err(map_xlsx)?;
                }
                ws.autofit();
            }
        }
        "AUDIT_TRAIL" => {
            let f: AuditTrailFilter = serde_json::from_value(filter)
                .map_err(|e| AppError::Validation(format!("Invalid AuditTrailFilter: {}", e)))?;
            let data = audit_trail_report(pool, f).await?;

            let ws = workbook.add_worksheet();
            ws.set_name("Audit Trail").map_err(map_xlsx)?;
            write_banner(ws, &styles, store_name, "Audit Trail Log Sistem", 7)?;
            let header_row = 3u32;
            write_headers(
                ws,
                &styles,
                header_row,
                &[
                    "Waktu",
                    "Username",
                    "Aksi",
                    "Entitas",
                    "ID Entitas",
                    "Nilai Lama (Old JSON)",
                    "Nilai Baru (New JSON)",
                    "Metadata",
                ],
            )?;

            let first_data = header_row + 1;
            let mut row = first_data;
            for item in &data.items {
                ws.write_string_with_format(row, 0, &item.created_at.format("%Y-%m-%d %H:%M:%S").to_string(), &styles.text).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 1, &item.username, &styles.text).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 2, &item.action, &styles.text).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 3, &item.entity_name, &styles.text).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 4, item.entity_id.as_deref().unwrap_or("-"), &styles.text).map_err(map_xlsx)?;
                let old_str = truncate_to_excel_cell_limit(
                    &item
                        .old_values
                        .as_ref()
                        .map(|v| serde_json::to_string(v).unwrap_or_default())
                        .unwrap_or_else(|| "-".to_string()),
                );
                let new_str = truncate_to_excel_cell_limit(
                    &item
                        .new_values
                        .as_ref()
                        .map(|v| serde_json::to_string(v).unwrap_or_default())
                        .unwrap_or_else(|| "-".to_string()),
                );
                let meta_str = truncate_to_excel_cell_limit(
                    &item
                        .metadata
                        .as_ref()
                        .map(|v| serde_json::to_string(v).unwrap_or_default())
                        .unwrap_or_else(|| "{}".to_string()),
                );
                ws.write_string_with_format(row, 5, &old_str, &styles.text_wrap).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 6, &new_str, &styles.text_wrap).map_err(map_xlsx)?;
                ws.write_string_with_format(row, 7, &meta_str, &styles.text_wrap).map_err(map_xlsx)?;
                row += 1;
            }
            if !data.items.is_empty() {
                let last_data = row - 1;
                ws.write_string_with_format(row, 0, "TOTAL LOGS", &styles.total_label).map_err(map_xlsx)?;
                ws.write_formula_with_format(
                    row,
                    1,
                    Formula::new(format!("=COUNTA(A{}:A{})", first_data + 1, last_data + 1)),
                    &styles.total_int,
                )
                .map_err(map_xlsx)?;
                for c in 2..=7 {
                    ws.write_string_with_format(row, c, "", &styles.total_label).map_err(map_xlsx)?;
                }
            }
            ws.autofit();
        }
        other => {
            return Err(AppError::Validation(format!(
                "Unsupported report_type for Excel export: '{}'",
                other
            )));
        }
    }

    let bytes = workbook.save_to_buffer().map_err(map_xlsx)?;
    Ok(bytes)
}
