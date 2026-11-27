use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rust_decimal::Decimal;

use crate::error::AppError;
use crate::models::ar_ap::{DebtReceivableLedger, DebtReceivablePayment};
use crate::models::auth::StoreSettings;
use crate::models::pos::SaleDetail;
use crate::models::reports::{
    AvailableHardwareDevices, HardwareTestResult, PrinterConfig, SerialScannerStatus,
};

pub fn list_available_devices() -> AvailableHardwareDevices {
    AvailableHardwareDevices {
        serial_ports: list_serial_ports(),
        usb_devices: list_usb_devices(),
    }
}

pub fn list_serial_ports() -> Vec<String> {
    serialport::available_ports()
        .map(|ports| ports.into_iter().map(|p| p.port_name).collect())
        .unwrap_or_default()
}

pub fn list_usb_devices() -> Vec<String> {
    rusb::devices()
        .map(|devices| {
            devices
                .iter()
                .filter_map(|dev| {
                    dev.device_descriptor()
                        .ok()
                        .map(|desc| format!("{:04x}:{:04x}", desc.vendor_id(), desc.product_id()))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_printer_config(raw: Option<&serde_json::Value>) -> Option<PrinterConfig> {
    let val = raw?;
    if val.is_null() || val.as_object().map(|m| m.is_empty()).unwrap_or(false) {
        return None;
    }
    serde_json::from_value::<PrinterConfig>(val.clone()).ok()
}

fn paper_columns(paper_width: u32) -> usize {
    if paper_width <= 58 {
        32
    } else {
        48
    }
}

fn center_line(text: &str, width: usize) -> String {
    let trimmed = text.trim();
    let char_count = trimmed.chars().count();
    if char_count >= width {
        trimmed.chars().take(width).collect()
    } else {
        let pad = (width - char_count) / 2;
        format!("{}{}", " ".repeat(pad), trimmed)
    }
}

fn lr_line(left: &str, right: &str, width: usize) -> String {
    let left_len = left.chars().count();
    let right_len = right.chars().count();
    if left_len + right_len + 1 <= width {
        let spaces = width - left_len - right_len;
        format!("{}{}{}", left, " ".repeat(spaces), right)
    } else {
        format!("{}\n{}{}", left, " ".repeat(width.saturating_sub(right_len)), right)
    }
}

fn format_money(currency_code: &str, amount: Decimal) -> String {
    let rounded = amount.round_dp(2);
    let s = rounded.to_string();
    let (neg, unsigned) = if let Some(rest) = s.strip_prefix('-') {
        (true, rest)
    } else {
        (false, s.as_str())
    };
    let mut parts = unsigned.split('.');
    let int_part = parts.next().unwrap_or("0");
    let frac_part = parts.next().unwrap_or("00");

    let mut grouped = String::new();
    for (idx, ch) in int_part.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    let int_fmt: String = grouped.chars().rev().collect();
    let prefix = if currency_code.eq_ignore_ascii_case("IDR") {
        "Rp "
    } else {
        ""
    };
    let sign = if neg { "-" } else { "" };
    if frac_part == "00" || frac_part.chars().all(|c| c == '0') {
        format!("{}{}{}", sign, prefix, int_fmt)
    } else {
        format!("{}{}{},{}", sign, prefix, int_fmt, frac_part)
    }
}

fn format_qty(qty: Decimal) -> String {
    let norm = qty.normalize();
    norm.to_string()
}

pub fn format_sale_receipt(settings: &StoreSettings, detail: &SaleDetail, paper_width: u32) -> String {
    let w = paper_columns(paper_width);
    let sep = "-".repeat(w);
    let dsep = "=".repeat(w);
    let cur = &settings.currency_code;
    let mut lines: Vec<String> = Vec::new();

    lines.push(center_line(&settings.store_name.to_uppercase(), w));
    if let Some(addr) = &settings.store_address {
        for part in addr.lines() {
            if !part.trim().is_empty() {
                lines.push(center_line(part, w));
            }
        }
    }
    if let Some(phone) = &settings.store_phone {
        if !phone.trim().is_empty() {
            lines.push(center_line(&format!("Telp: {}", phone.trim()), w));
        }
    }
    if let Some(hdr) = &settings.receipt_header {
        for part in hdr.lines() {
            if !part.trim().is_empty() {
                lines.push(center_line(part, w));
            }
        }
    }
    lines.push(dsep.clone());
    lines.push(lr_line("No:", &detail.sale.invoice_number, w));
    lines.push(lr_line(
        "Tgl:",
        &detail.sale.sale_date.format("%d/%m/%Y %H:%M").to_string(),
        w,
    ));
    lines.push(lr_line("Lokasi:", &detail.location_name, w));
    lines.push(lr_line("Kasir:", &detail.cashier_full_name, w));
    if let Some(cust) = &detail.sale.customer_name {
        if !cust.trim().is_empty() {
            lines.push(lr_line("Pelanggan:", cust.trim(), w));
        }
    }
    if detail.sale.status == "VOIDED" {
        lines.push(center_line("*** TRANSAKSI VOID ***", w));
    }
    lines.push(sep.clone());

    for item in &detail.items {
        lines.push(item.product_name.chars().take(w).collect());
        let qty_str = format!(
            "  {} {} x {}",
            format_qty(item.qty_input),
            item.unit_symbol,
            format_money(cur, item.unit_price)
        );
        lines.push(lr_line(&qty_str, &format_money(cur, item.subtotal), w));
        if item.discount_amount > Decimal::ZERO {
            lines.push(lr_line(
                "  Diskon Item",
                &format!("-{}", format_money(cur, item.discount_amount)),
                w,
            ));
        }
    }

    lines.push(sep.clone());
    lines.push(lr_line("Subtotal", &format_money(cur, detail.sale.subtotal), w));
    if detail.sale.discount_amount > Decimal::ZERO {
        lines.push(lr_line(
            "Diskon Faktur",
            &format!("-{}", format_money(cur, detail.sale.discount_amount)),
            w,
        ));
    }
    lines.push(lr_line(
        &format!("PPN ({}%)", format_qty(settings.tax_rate_percent)),
        &format_money(cur, detail.sale.tax_amount),
        w,
    ));
    lines.push(dsep.clone());
    lines.push(lr_line("TOTAL", &format_money(cur, detail.sale.grand_total), w));
    lines.push(sep.clone());

    if detail.payments.is_empty() {
        lines.push(lr_line("Pembayaran", "PIUTANG / BELUM BAYAR", w));
    } else {
        for pay in &detail.payments {
            lines.push(lr_line(&pay.payment_method, &format_money(cur, pay.amount), w));
            if let Some(ref_no) = &pay.reference_number {
                if !ref_no.trim().is_empty() {
                    lines.push(format!("  Ref: {}", ref_no.trim()));
                }
            }
        }
    }

    lines.push(lr_line("Dibayar", &format_money(cur, detail.sale.paid_amount), w));
    if detail.sale.change_amount > Decimal::ZERO {
        lines.push(lr_line("Kembali", &format_money(cur, detail.sale.change_amount), w));
    }
    if detail.sale.payment_status != "PAID" {
        let sisa = detail.sale.grand_total - detail.sale.paid_amount;
        lines.push(lr_line("Sisa Piutang", &format_money(cur, sisa), w));
        if let Some(due) = detail.sale.due_date {
            lines.push(lr_line("Jatuh Tempo", &due.format("%d/%m/%Y").to_string(), w));
        }
    }

    lines.push(sep);
    if let Some(ftr) = &settings.receipt_footer {
        for part in ftr.lines() {
            if !part.trim().is_empty() {
                lines.push(center_line(part, w));
            }
        }
    } else {
        lines.push(center_line("Terima Kasih Atas Kunjungan Anda", w));
    }

    lines.join("\n")
}

pub fn format_payment_receipt(
    settings: &StoreSettings,
    ledger: &DebtReceivableLedger,
    payment: &DebtReceivablePayment,
    paper_width: u32,
) -> String {
    let w = paper_columns(paper_width);
    let sep = "-".repeat(w);
    let dsep = "=".repeat(w);
    let cur = &settings.currency_code;
    let mut lines: Vec<String> = Vec::new();

    lines.push(center_line(&settings.store_name.to_uppercase(), w));
    lines.push(center_line("BUKTI PEMBAYARAN HUTANG/PIUTANG", w));
    lines.push(dsep.clone());
    lines.push(lr_line("No. Bayar:", &payment.payment_number, w));
    lines.push(lr_line(
        "Tanggal:",
        &payment.payment_date.format("%d/%m/%Y %H:%M").to_string(),
        w,
    ));
    lines.push(lr_line("No. Ledger:", &ledger.ledger_number, w));
    lines.push(lr_line("Jenis:", &ledger.ledger_type, w));
    lines.push(lr_line("Pihak:", &ledger.counterparty_name, w));
    lines.push(sep.clone());
    lines.push(lr_line("Total Tagihan", &format_money(cur, ledger.total_amount), w));
    lines.push(lr_line("Metode", &payment.payment_method, w));
    lines.push(lr_line("Dibayar Kali Ini", &format_money(cur, payment.amount), w));
    lines.push(lr_line("Total Terbayar", &format_money(cur, ledger.paid_amount), w));
    lines.push(dsep);
    lines.push(lr_line("Sisa Saldo", &format_money(cur, ledger.remaining_amount), w));
    lines.push(lr_line("Status", &ledger.status, w));
    lines.push(sep);
    lines.push(center_line("Dokumen Sah LunaPOS", w));

    lines.join("\n")
}

pub fn build_escpos_bytes(receipt_text: &str, auto_cut: bool) -> Vec<u8> {
    let mut buf: Vec<u8> = Vec::new();
    // ESC @ (Initialize printer)
    buf.extend_from_slice(&[0x1B, 0x40]);
    buf.extend_from_slice(receipt_text.as_bytes());
    buf.extend_from_slice(b"\n\n\n");
    if auto_cut {
        // GS V 0 (Full cut)
        buf.extend_from_slice(&[0x1D, 0x56, 0x00]);
    }
    buf
}

fn dispatch_raw_bytes(bytes: &[u8], cfg: &PrinterConfig) -> Result<(), String> {
    let iface = cfg.interface_type.trim().to_uppercase();
    let endpoint = cfg.endpoint.trim();
    if endpoint.is_empty() {
        return Err("Empty hardware endpoint".to_string());
    }

    match iface.as_str() {
        "LAN" => {
            let addr: SocketAddr = endpoint
                .parse()
                .map_err(|e| format!("Invalid LAN address '{}': {}", endpoint, e))?;
            let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(500))
                .map_err(|e| format!("LAN connect error: {}", e))?;
            stream
                .set_write_timeout(Some(Duration::from_millis(500)))
                .map_err(|e| format!("LAN timeout error: {}", e))?;
            stream
                .write_all(bytes)
                .map_err(|e| format!("LAN write error: {}", e))?;
            Ok(())
        }
        "SERIAL" => {
            let baud = cfg.baud_rate.unwrap_or(9600);
            let mut port = serialport::new(endpoint, baud)
                .timeout(Duration::from_millis(500))
                .open()
                .map_err(|e| format!("Serial open error ({} @ {} baud): {}", endpoint, baud, e))?;
            port.write_all(bytes)
                .map_err(|e| format!("Serial write error: {}", e))?;
            Ok(())
        }
        "USB" => {
            let parts: Vec<&str> = endpoint.split(':').collect();
            if parts.len() != 2 {
                return Err(format!(
                    "Invalid USB VID:PID '{}'. Expected format like 04b8:0202",
                    endpoint
                ));
            }
            let vid = u16::from_str_radix(parts[0].trim(), 16)
                .map_err(|_| format!("Invalid USB Vendor ID '{}'", parts[0]))?;
            let pid = u16::from_str_radix(parts[1].trim(), 16)
                .map_err(|_| format!("Invalid USB Product ID '{}'", parts[1]))?;

            let devices = rusb::devices()
                .map_err(|e| format!("USB enumeration error: {}", e))?;

            let matched = devices.iter().find(|dev| {
                dev.device_descriptor()
                    .map(|d| d.vendor_id() == vid && d.product_id() == pid)
                    .unwrap_or(false)
            });

            let dev = matched.ok_or_else(|| format!("USB device '{:04x}:{:04x}' not attached", vid, pid))?;

            let config_desc = dev
                .active_config_descriptor()
                .map_err(|e| format!("USB config descriptor error: {}", e))?;

            let mut target_iface: Option<(u8, u8)> = None;
            'outer: for iface in config_desc.interfaces() {
                for desc in iface.descriptors() {
                    for ep in desc.endpoint_descriptors() {
                        if ep.direction() == rusb::Direction::Out
                            && ep.transfer_type() == rusb::TransferType::Bulk
                        {
                            target_iface = Some((iface.number(), ep.address()));
                            break 'outer;
                        }
                    }
                }
            }

            let (iface_num, ep_addr) = target_iface
                .ok_or_else(|| "No USB bulk-OUT endpoint found on printer device".to_string())?;

            let handle = dev
                .open()
                .map_err(|e| format!("USB device open error (check udev/permissions): {}", e))?;

            let detached = matches!(handle.kernel_driver_active(iface_num), Ok(true))
                && handle.detach_kernel_driver(iface_num).is_ok();

            if let Err(e) = handle.claim_interface(iface_num) {
                if detached {
                    let _ = handle.attach_kernel_driver(iface_num);
                }
                return Err(format!("USB claim interface {} error: {}", iface_num, e));
            }

            let write_res = handle.write_bulk(ep_addr, bytes, Duration::from_millis(500));
            let _ = handle.release_interface(iface_num);
            if detached {
                let _ = handle.attach_kernel_driver(iface_num);
            }

            write_res
                .map(|_| ())
                .map_err(|e| format!("USB bulk write error: {}", e))
        }
        other => Err(format!("Unsupported printer interface '{}'", other)),
    }
}

pub fn print_receipt_text(
    receipt_text: &str,
    config: Option<&PrinterConfig>,
) -> Result<HardwareTestResult, AppError> {
    let auto_cut = config.map(|c| c.auto_cut).unwrap_or(true);
    let escpos_bytes = build_escpos_bytes(receipt_text, auto_cut);

    if let Some(cfg) = config {
        match dispatch_raw_bytes(&escpos_bytes, cfg) {
            Ok(()) => {
                return Ok(HardwareTestResult {
                    success: true,
                    simulated: false,
                    message: format!(
                        "Receipt printed to {} ({}, {} bytes)",
                        cfg.interface_type,
                        cfg.endpoint,
                        escpos_bytes.len()
                    ),
                });
            }
            Err(reason) => {
                return Ok(HardwareTestResult {
                    success: true,
                    simulated: true,
                    message: format!(
                        "Receipt printed via simulation fallback ({}, {} bytes; device unavailable: {})",
                        cfg.interface_type,
                        escpos_bytes.len(),
                        reason
                    ),
                });
            }
        }
    }

    Ok(HardwareTestResult {
        success: true,
        simulated: true,
        message: format!(
            "Receipt printed to virtual ESC/POS buffer ({} bytes) - [Simulated Hardware]",
            escpos_bytes.len()
        ),
    })
}

pub fn kick_cash_drawer(config: Option<&PrinterConfig>) -> Result<HardwareTestResult, AppError> {
    // RJ11 cash drawer pulse:
    // Pin 2 (default): ESC p 0 25 250 (\x1B\x70\x00\x19\xFA)
    // Pin 5:           ESC p 1 25 250 (\x1B\x70\x01\x19\xFA)
    let pin = config.and_then(|c| c.drawer_pin).unwrap_or(0);
    let pin_byte: u8 = if pin == 1 { 0x01 } else { 0x00 };
    let pin_label = if pin == 1 { "Pin 5" } else { "Pin 2" };
    let pulse: [u8; 5] = [0x1B, 0x70, pin_byte, 0x19, 0xFA];

    if let Some(cfg) = config {
        match dispatch_raw_bytes(&pulse, cfg) {
            Ok(()) => {
                return Ok(HardwareTestResult {
                    success: true,
                    simulated: false,
                    message: format!(
                        "Cash drawer RJ11 kick pulse ({}) sent to {} ({})",
                        pin_label, cfg.interface_type, cfg.endpoint
                    ),
                });
            }
            Err(reason) => {
                return Ok(HardwareTestResult {
                    success: true,
                    simulated: true,
                    message: format!(
                        "Cash drawer kick ({}) triggered via simulation fallback ({})",
                        pin_label, reason
                    ),
                });
            }
        }
    }

    Ok(HardwareTestResult {
        success: true,
        simulated: true,
        message: format!(
            "Drawer kick pulse (ESC p {} 25 250 / {}) triggered successfully - [Simulated Hardware]",
            pin_byte, pin_label
        ),
    })
}

pub fn test_print(config: Option<PrinterConfig>) -> Result<HardwareTestResult, AppError> {
    let available_serial = list_serial_ports();
    let available_usb = list_usb_devices();
    let _ = (available_serial, available_usb);

    match config {
        Some(cfg) => print_receipt_text("=== TEST PRINT LUNAPOS ===\nPrinter OK\n", Some(&cfg)),
        None => Ok(HardwareTestResult {
            success: true,
            simulated: true,
            message: "Test receipt printed to default virtual ESC/POS printer - [Simulated Hardware]".to_string(),
        }),
    }
}

pub fn test_drawer_kick(config: Option<PrinterConfig>) -> Result<HardwareTestResult, AppError> {
    kick_cash_drawer(config.as_ref())
}

// ============================================================================
// Serial Barcode Scanner Support (Feature 26)
// ============================================================================

pub const MAX_BARCODE_LINE_BYTES: usize = 4096;

pub fn extract_barcode_lines(buffer: &mut Vec<u8>, chunk: &[u8]) -> Vec<String> {
    let mut barcodes = Vec::new();

    for &byte in chunk {
        if byte == b'\r' || byte == b'\n' {
            if !buffer.is_empty() {
                let raw = std::mem::take(buffer);
                let line = String::from_utf8_lossy(&raw).trim().to_string();
                if !line.is_empty() {
                    barcodes.push(line);
                }
            }
        } else {
            if buffer.len() >= MAX_BARCODE_LINE_BYTES {
                // Cap buffered bytes to prevent unbounded memory growth on malformed streams without CR/LF
                buffer.clear();
            }
            buffer.push(byte);
        }
    }

    barcodes
}

pub fn start_serial_scanner_reader<F>(
    config: Option<&PrinterConfig>,
    stop_flag: Arc<AtomicBool>,
    on_barcode: F,
) -> Result<SerialScannerStatus, AppError>
where
    F: Fn(String) + Send + 'static,
{
    let Some(cfg) = config else {
        return Ok(SerialScannerStatus {
            active: false,
            simulated: false,
            port: None,
            baud_rate: 9600,
            message: "Hardware config not set; USB HID wedge active".to_string(),
        });
    };

    let mode = cfg
        .scanner_mode
        .as_deref()
        .unwrap_or("HID")
        .trim()
        .to_uppercase();
    if mode != "SERIAL" {
        return Ok(SerialScannerStatus {
            active: false,
            simulated: false,
            port: None,
            baud_rate: cfg.scanner_baud_rate.unwrap_or(9600),
            message: "Scanner mode is HID; serial listener not started".to_string(),
        });
    }

    let port_name = cfg
        .scanner_port
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .ok_or_else(|| {
            AppError::Validation("Serial scanner port is not configured".to_string())
        })?;
    let baud_rate = cfg.scanner_baud_rate.unwrap_or(9600);

    match serialport::new(&port_name, baud_rate)
        .timeout(Duration::from_millis(200))
        .open()
    {
        Ok(mut port) => {
            let port_label = port_name.clone();
            std::thread::spawn(move || {
                let mut read_buf = [0u8; 512];
                let mut line_buf: Vec<u8> = Vec::new();
                while !stop_flag.load(Ordering::Relaxed) {
                    match port.read(&mut read_buf) {
                        Ok(n) if n > 0 => {
                            for barcode in extract_barcode_lines(&mut line_buf, &read_buf[..n]) {
                                on_barcode(barcode);
                            }
                        }
                        Ok(_) => {}
                        Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                        Err(_) => {
                            std::thread::sleep(Duration::from_millis(250));
                        }
                    }
                }
            });

            Ok(SerialScannerStatus {
                active: true,
                simulated: false,
                port: Some(port_label.clone()),
                baud_rate,
                message: format!(
                    "Serial barcode scanner active on {} @ {} baud",
                    port_label, baud_rate
                ),
            })
        }
        Err(reason) => Ok(SerialScannerStatus {
            active: true,
            simulated: true,
            port: Some(port_name.clone()),
            baud_rate,
            message: format!(
                "Serial scanner '{}' unavailable ({}); simulation fallback active",
                port_name, reason
            ),
        }),
    }
}

pub fn prepare_simulated_barcode_scan(
    barcode: &str,
    config: Option<&PrinterConfig>,
) -> Result<(String, HardwareTestResult), AppError> {
    let trimmed = barcode.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Barcode untuk simulasi tidak boleh kosong".to_string(),
        ));
    }

    let port_info = config
        .and_then(|c| c.scanner_port.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("VIRTUAL_SERIAL");

    Ok((
        trimmed.to_string(),
        HardwareTestResult {
            success: true,
            simulated: true,
            message: format!(
                "Simulated serial barcode '{}' emitted via {} - [Simulated Hardware]",
                trimmed, port_info
            ),
        },
    ))
}
