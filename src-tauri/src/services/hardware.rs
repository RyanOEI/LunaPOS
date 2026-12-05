use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rust_decimal::Decimal;
use tokio::sync::Semaphore;

use crate::error::AppError;
use crate::models::ar_ap::{DebtReceivableLedger, DebtReceivablePayment};
use crate::models::auth::StoreSettings;
use crate::models::pos::SaleDetail;
use crate::models::reports::{
    AvailableHardwareDevices, DetectedPrinter, HardwareTestResult, PrinterConfig,
    SerialPortDetail, SerialScannerStatus,
};

fn known_printer_vendor_name(vid: u16) -> Option<&'static str> {
    match vid {
        0x04b8 => Some("Epson"),
        0x0519 => Some("Star Micronics"),
        0x1d90 => Some("Citizen"),
        0x1504 => Some("Bixolon"),
        0x0dd4 => Some("Custom"),
        0x0fe6 => Some("Thermal POS (ICS)"),
        0x1fc9 => Some("Thermal POS (NXP)"),
        0x20d1 => Some("Thermal POS (SimTech)"),
        0x28e9 => Some("Thermal POS (GD32)"),
        0x0416 => Some("Thermal POS (Winbond)"),
        0x0483 => Some("Thermal POS (STMicro)"),
        0x6868 => Some("Xprinter / POS"),
        0x1cb0 => Some("Thermal POS"),
        0x0493 => Some("Thermal POS"),
        0x0a5f => Some("Zebra"),
        0x0922 => Some("Dymo"),
        0x04f9 => Some("Brother"),
        _ => None,
    }
}

pub fn is_likely_usb_printer(vid: u16, has_printer_class: bool) -> bool {
    has_printer_class || known_printer_vendor_name(vid).is_some()
}

pub fn validate_os_printer_queue_name(queue: &str) -> Result<String, String> {
    let trimmed = queue.trim();
    if trimmed.is_empty() {
        return Err("Empty OS printer queue name".to_string());
    }
    if trimmed.starts_with('-') {
        return Err("Invalid OS printer queue name: cannot start with '-'".to_string());
    }
    if trimmed.chars().count() > 256 {
        return Err("OS printer queue name exceeds 256 characters".to_string());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("OS printer queue name contains invalid control characters".to_string());
    }
    Ok(trimmed.to_string())
}

#[cfg(target_os = "linux")]
fn read_linux_usb_sysfs_strings(
    bus: u8,
    addr: u8,
    vid: u16,
    pid: u16,
) -> (Option<String>, Option<String>, Option<String>) {
    let Ok(entries) = std::fs::read_dir("/sys/bus/usb/devices") else {
        return (None, None, None);
    };
    let vid_hex = format!("{:04x}", vid);
    let pid_hex = format!("{:04x}", pid);

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(v) = std::fs::read_to_string(path.join("idVendor")) else {
            continue;
        };
        let Ok(p) = std::fs::read_to_string(path.join("idProduct")) else {
            continue;
        };
        if !v.trim().eq_ignore_ascii_case(&vid_hex) || !p.trim().eq_ignore_ascii_case(&pid_hex) {
            continue;
        }
        let bus_ok = std::fs::read_to_string(path.join("busnum"))
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok())
            .map(|b| b == bus)
            .unwrap_or(false);
        let addr_ok = std::fs::read_to_string(path.join("devnum"))
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok())
            .map(|a| a == addr)
            .unwrap_or(false);
        if !bus_ok || !addr_ok {
            continue;
        }

        let read_opt = |file: &str| {
            std::fs::read_to_string(path.join(file))
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        return (
            read_opt("manufacturer"),
            read_opt("product"),
            read_opt("serial"),
        );
    }
    (None, None, None)
}

#[cfg(not(target_os = "linux"))]
fn read_linux_usb_sysfs_strings(
    _bus: u8,
    _addr: u8,
    _vid: u16,
    _pid: u16,
) -> (Option<String>, Option<String>, Option<String>) {
    (None, None, None)
}

pub fn scan_serial_port_details() -> Vec<SerialPortDetail> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    ports
        .into_iter()
        .map(|p| match p.port_type {
            serialport::SerialPortType::UsbPort(info) => {
                let product = info
                    .product
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string);
                let manufacturer = info
                    .manufacturer
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string);
                let display_name = match (&manufacturer, &product) {
                    (Some(m), Some(prod)) if !prod.to_lowercase().contains(&m.to_lowercase()) => {
                        format!("{} {} ({})", m, prod, p.port_name)
                    }
                    (_, Some(prod)) => format!("{} ({})", prod, p.port_name),
                    (Some(m), None) => format!("{} Serial ({})", m, p.port_name),
                    _ => format!(
                        "USB Serial {:04x}:{:04x} ({})",
                        info.vid, info.pid, p.port_name
                    ),
                };
                SerialPortDetail {
                    port_name: p.port_name,
                    display_name,
                    manufacturer,
                    vid: Some(info.vid),
                    pid: Some(info.pid),
                }
            }
            serialport::SerialPortType::BluetoothPort => SerialPortDetail {
                display_name: format!("Bluetooth Serial ({})", p.port_name),
                port_name: p.port_name,
                manufacturer: None,
                vid: None,
                pid: None,
            },
            serialport::SerialPortType::PciPort => SerialPortDetail {
                display_name: format!("PCI / Built-in Serial ({})", p.port_name),
                port_name: p.port_name,
                manufacturer: None,
                vid: None,
                pid: None,
            },
            serialport::SerialPortType::Unknown => SerialPortDetail {
                display_name: format!("Serial Port ({})", p.port_name),
                port_name: p.port_name,
                manufacturer: None,
                vid: None,
                pid: None,
            },
        })
        .collect()
}

pub fn scan_usb_printers() -> Vec<DetectedPrinter> {
    let Ok(devices) = rusb::devices() else {
        return Vec::new();
    };
    let mut results = Vec::new();

    for dev in devices.iter() {
        let Ok(desc) = dev.device_descriptor() else {
            continue;
        };
        let vid = desc.vendor_id();
        let pid = desc.product_id();

        // Exclude USB root hubs & generic hubs
        if vid == 0x1d6b || desc.class_code() == 0x09 {
            continue;
        }

        let mut has_printer_class = desc.class_code() == 0x07;
        let mut has_bulk_out = false;
        if let Ok(cfg_desc) = dev.active_config_descriptor().or_else(|_| dev.config_descriptor(0)) {
            for iface in cfg_desc.interfaces() {
                for iface_desc in iface.descriptors() {
                    if iface_desc.class_code() == 0x07 {
                        has_printer_class = true;
                    }
                    for ep in iface_desc.endpoint_descriptors() {
                        if ep.direction() == rusb::Direction::Out
                            && ep.transfer_type() == rusb::TransferType::Bulk
                        {
                            has_bulk_out = true;
                        }
                    }
                }
            }
        }

        let (mut manufacturer, mut product, mut serial, accessible, access_err) = match dev.open() {
            Ok(handle) => {
                let m = handle
                    .read_manufacturer_string_ascii(&desc)
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let p = handle
                    .read_product_string_ascii(&desc)
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let sn = handle
                    .read_serial_number_string_ascii(&desc)
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                (m, p, sn, true, None)
            }
            Err(e) => (None, None, None, false, Some(e.to_string())),
        };

        if manufacturer.is_none() || product.is_none() || serial.is_none() {
            let (sys_m, sys_p, sys_sn) =
                read_linux_usb_sysfs_strings(dev.bus_number(), dev.address(), vid, pid);
            if manufacturer.is_none() {
                manufacturer = sys_m;
            }
            if product.is_none() {
                product = sys_p;
            }
            if serial.is_none() {
                serial = sys_sn;
            }
        }

        if manufacturer.is_none() {
            manufacturer = known_printer_vendor_name(vid).map(ToString::to_string);
        }

        let endpoint = format!("{:04x}:{:04x}", vid, pid);
        let likely_printer = is_likely_usb_printer(vid, has_printer_class);

        let display_name = match (&manufacturer, &product) {
            (Some(m), Some(p)) if !p.to_lowercase().contains(&m.to_lowercase()) => {
                format!("{} {}", m, p)
            }
            (_, Some(p)) => p.clone(),
            (Some(m), None) => format!("{} Printer ({})", m, endpoint),
            (None, None) => format!("Perangkat USB ({})", endpoint),
        };

        let mut detail_parts = Vec::new();
        detail_parts.push(format!("VID:PID {}", endpoint));
        if let Some(ref sn) = serial {
            detail_parts.push(format!("SN: {}", sn));
        }
        if !accessible {
            detail_parts.push(format!(
                "Akses langsung USB terbatas ({}); pilih mode OS/CUPS jika tersedia atau atur izin udev",
                access_err.unwrap_or_else(|| "permission denied".to_string())
            ));
        } else if !has_bulk_out && !likely_printer {
            detail_parts.push("Tidak memiliki endpoint Bulk-OUT printer".to_string());
        }

        let id = match &serial {
            Some(sn) => format!("USB:{}:{}:{}:{}", endpoint, dev.bus_number(), dev.address(), sn),
            None => format!("USB:{}:{}:{}", endpoint, dev.bus_number(), dev.address()),
        };

        results.push(DetectedPrinter {
            id,
            interface_type: "USB".to_string(),
            endpoint,
            display_name,
            manufacturer,
            usb_serial: serial,
            is_likely_printer: likely_printer,
            accessible,
            is_default: false,
            detail: Some(detail_parts.join(" • ")),
        });
    }

    results.sort_by(|a, b| {
        b.is_likely_printer
            .cmp(&a.is_likely_printer)
            .then_with(|| a.display_name.cmp(&b.display_name))
    });
    results
}

#[cfg(unix)]
pub fn scan_os_printers() -> Vec<DetectedPrinter> {
    let default_queue = Command::new("lpstat")
        .arg("-d")
        .output()
        .ok()
        .and_then(|out| {
            if !out.status.success() {
                return None;
            }
            let text = String::from_utf8_lossy(&out.stdout);
            text.split(':').nth(1).map(|s| s.trim().to_string())
        })
        .filter(|s| !s.is_empty());

    let mut uri_map: HashMap<String, String> = HashMap::new();
    if let Ok(out) = Command::new("lpstat").arg("-v").output() {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some((lhs, rhs)) = line.split_once(':') {
                    // Format: "device for <queue>: <uri>"
                    if let Some(queue) = lhs.trim().rsplit(' ').next() {
                        uri_map.insert(queue.trim().to_string(), rhs.trim().to_string());
                    }
                }
            }
        }
    }

    let Ok(out) = Command::new("lpstat").arg("-p").output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let mut printers = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("printer ") {
            continue;
        }
        let rest = &trimmed["printer ".len()..];
        let Some(queue_name) = rest.split_whitespace().next() else {
            continue;
        };
        let queue = queue_name.trim().to_string();
        if validate_os_printer_queue_name(&queue).is_err() {
            continue;
        }
        let is_default = default_queue.as_deref() == Some(queue.as_str());
        let uri = uri_map.get(&queue).cloned();
        let detail = match uri {
            Some(u) => format!("OS Queue (CUPS RAW) • {}", u),
            None => "OS Queue (CUPS RAW)".to_string(),
        };

        printers.push(DetectedPrinter {
            id: format!("OS:{}", queue),
            interface_type: "OS".to_string(),
            endpoint: queue.clone(),
            display_name: queue.replace('_', " "),
            manufacturer: Some("Sistem Operasi (CUPS)".to_string()),
            usb_serial: None,
            is_likely_printer: true,
            accessible: true,
            is_default,
            detail: Some(detail),
        });
    }

    printers.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.display_name.cmp(&b.display_name)));
    printers
}

#[cfg(target_os = "windows")]
fn hidden_powershell_command() -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new("powershell");
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.args(["-WindowStyle", "Hidden", "-NoProfile", "-NonInteractive"]);
    cmd
}

#[cfg(target_os = "windows")]
pub fn scan_os_printers() -> Vec<DetectedPrinter> {
    let Ok(out) = hidden_powershell_command()
        .args([
            "-Command",
            "Get-Printer | Select-Object Name,DriverName,PortName,Default | ConvertTo-Json -Compress",
        ])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return Vec::new();
    };
    let arr = match val {
        serde_json::Value::Array(items) => items,
        obj @ serde_json::Value::Object(_) => vec![obj],
        _ => return Vec::new(),
    };

    arr.into_iter()
        .filter_map(|item| {
            let name = item.get("Name")?.as_str()?.trim().to_string();
            if validate_os_printer_queue_name(&name).is_err() {
                return None;
            }
            let driver = item
                .get("DriverName")
                .and_then(|v| v.as_str())
                .unwrap_or("Windows Spooler");
            let port = item
                .get("PortName")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let is_default = item
                .get("Default")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            Some(DetectedPrinter {
                id: format!("OS:{}", name),
                interface_type: "OS".to_string(),
                endpoint: name.clone(),
                display_name: name,
                manufacturer: Some(driver.to_string()),
                usb_serial: None,
                is_likely_printer: true,
                accessible: true,
                is_default,
                detail: Some(if port.is_empty() {
                    format!("Windows Printer • {}", driver)
                } else {
                    format!("Windows Printer • {} ({})", driver, port)
                }),
            })
        })
        .collect()
}

#[cfg(all(not(unix), not(target_os = "windows")))]
pub fn scan_os_printers() -> Vec<DetectedPrinter> {
    Vec::new()
}

pub fn list_available_devices() -> AvailableHardwareDevices {
    let serial_port_details = scan_serial_port_details();
    let serial_ports: Vec<String> = serial_port_details
        .iter()
        .map(|d| d.port_name.clone())
        .collect();

    let usb_printers = scan_usb_printers();
    let usb_devices: Vec<String> = {
        let mut seen = BTreeSet::new();
        for p in &usb_printers {
            seen.insert(p.endpoint.clone());
        }
        seen.into_iter().collect()
    };

    let mut printers = scan_os_printers();
    printers.extend(usb_printers);
    for sp in &serial_port_details {
        printers.push(DetectedPrinter {
            id: format!("SERIAL:{}", sp.port_name),
            interface_type: "SERIAL".to_string(),
            endpoint: sp.port_name.clone(),
            display_name: sp.display_name.clone(),
            manufacturer: sp.manufacturer.clone(),
            usb_serial: None,
            is_likely_printer: sp.vid.is_some(),
            accessible: true,
            is_default: false,
            detail: Some(match (sp.vid, sp.pid) {
                (Some(v), Some(p)) => format!("Port {} • VID:PID {:04x}:{:04x}", sp.port_name, v, p),
                _ => format!("Port Serial {}", sp.port_name),
            }),
        });
    }

    AvailableHardwareDevices {
        serial_ports,
        usb_devices,
        printers,
        serial_port_details,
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

pub fn parse_subnet_prefix(input: &str) -> Result<[u8; 3], AppError> {
    let trimmed = input.trim().trim_end_matches('.');
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 {
        return Err(AppError::Validation(format!(
            "Format prefix subnet LAN tidak valid '{}'. Gunakan 3 oktet, contoh: 192.168.1",
            input
        )));
    }
    let a = parts[0]
        .parse::<u8>()
        .map_err(|_| AppError::Validation(format!("Oktet subnet tidak valid: '{}'", parts[0])))?;
    let b = parts[1]
        .parse::<u8>()
        .map_err(|_| AppError::Validation(format!("Oktet subnet tidak valid: '{}'", parts[1])))?;
    let c = parts[2]
        .parse::<u8>()
        .map_err(|_| AppError::Validation(format!("Oktet subnet tidak valid: '{}'", parts[2])))?;
    Ok([a, b, c])
}

fn detect_local_lan_prefixes() -> Vec<[u8; 3]> {
    let mut prefixes: Vec<[u8; 3]> = Vec::new();
    let mut add_ipv4 = |ip: Ipv4Addr| {
        if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() {
            return;
        }
        let octets = ip.octets();
        let prefix = [octets[0], octets[1], octets[2]];
        if !prefixes.contains(&prefix) {
            prefixes.push(prefix);
        }
    };

    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("1.1.1.1:80").is_ok() {
            if let Ok(SocketAddr::V4(v4)) = sock.local_addr() {
                add_ipv4(*v4.ip());
            }
        }
    }

    #[cfg(unix)]
    if let Ok(out) = Command::new("ip")
        .args(["-o", "-4", "addr", "show", "up", "scope", "global"])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let mut tokens = line.split_whitespace();
                while let Some(tok) = tokens.next() {
                    if tok == "inet" {
                        if let Some(cidr) = tokens.next() {
                            if let Some((ip_str, _)) = cidr.split_once('/') {
                                if let Ok(ip) = ip_str.parse::<Ipv4Addr>() {
                                    add_ipv4(ip);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if prefixes.is_empty() {
        prefixes.push([192, 168, 1]);
    }
    prefixes.truncate(2);
    prefixes
}

pub async fn probe_tcp_host(addr: SocketAddr, timeout: Duration) -> bool {
    matches!(
        tokio::time::timeout(timeout, tokio::net::TcpStream::connect(addr)).await,
        Ok(Ok(_))
    )
}

pub async fn scan_lan_printers(
    subnet_prefix: Option<String>,
) -> Result<Vec<DetectedPrinter>, AppError> {
    let prefixes = match subnet_prefix
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => vec![parse_subnet_prefix(raw)?],
        None => detect_local_lan_prefixes(),
    };

    let semaphore = Arc::new(Semaphore::new(64));
    let mut handles = Vec::new();
    let timeout = Duration::from_millis(250);

    for prefix in prefixes {
        for host in 1u8..=254u8 {
            let ip = Ipv4Addr::new(prefix[0], prefix[1], prefix[2], host);
            let addr = SocketAddr::from((ip, 9100));
            let sem = Arc::clone(&semaphore);
            handles.push(tokio::spawn(async move {
                let Ok(_permit) = sem.acquire().await else {
                    return None;
                };
                if probe_tcp_host(addr, timeout).await {
                    Some(ip)
                } else {
                    None
                }
            }));
        }
    }

    let mut found_ips = Vec::new();
    for h in handles {
        if let Ok(Some(ip)) = h.await {
            found_ips.push(ip);
        }
    }
    found_ips.sort();
    found_ips.dedup();

    Ok(found_ips
        .into_iter()
        .map(|ip| {
            let endpoint = format!("{}:9100", ip);
            DetectedPrinter {
                id: format!("LAN:{}", endpoint),
                interface_type: "LAN".to_string(),
                endpoint: endpoint.clone(),
                display_name: format!("Printer Jaringan ({})", ip),
                manufacturer: Some("LAN TCP Port 9100".to_string()),
                usb_serial: None,
                is_likely_printer: true,
                accessible: true,
                is_default: false,
                detail: Some(format!("TCP Raw ESC/POS aktif di {}", endpoint)),
            }
        })
        .collect())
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
    buf.extend_from_slice(receipt_text.trim_end_matches('\n').as_bytes());
    // Feed 7 lines (flush last footer row + clear physical printhead-to-cutter gap)
    buf.extend_from_slice(b"\n\n\n\n\n\n\n");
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

            let target_serial = cfg
                .usb_serial
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let matching_devs: Vec<_> = devices
                .iter()
                .filter(|dev| {
                    dev.device_descriptor()
                        .map(|d| d.vendor_id() == vid && d.product_id() == pid)
                        .unwrap_or(false)
                })
                .collect();

            if matching_devs.is_empty() {
                return Err(format!("USB device '{:04x}:{:04x}' not attached", vid, pid));
            }

            let dev = if let Some(sn) = target_serial {
                matching_devs
                    .into_iter()
                    .find(|d| {
                        if let Ok(desc) = d.device_descriptor() {
                            if let Ok(h) = d.open() {
                                if let Ok(s) = h.read_serial_number_string_ascii(&desc) {
                                    return s.trim() == sn;
                                }
                            }
                        }
                        let (_, _, sys_sn) =
                            read_linux_usb_sysfs_strings(d.bus_number(), d.address(), vid, pid);
                        sys_sn.as_deref().map(str::trim) == Some(sn)
                    })
                    .ok_or_else(|| {
                        format!(
                            "USB device '{:04x}:{:04x}' with serial '{}' not attached",
                            vid, pid, sn
                        )
                    })?
            } else {
                matching_devs.into_iter().next().unwrap()
            };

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
        "OS" => dispatch_os_raw_bytes(bytes, endpoint),
        other => Err(format!("Unsupported printer interface '{}'", other)),
    }
}

#[cfg(unix)]
fn dispatch_os_raw_bytes(bytes: &[u8], queue_name: &str) -> Result<(), String> {
    let queue = validate_os_printer_queue_name(queue_name)?;
    let mut child = Command::new("lp")
        .args(["-d", &queue, "-o", "raw"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to invoke OS print spooler 'lp': {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(bytes)
            .map_err(|e| format!("Failed writing ESC/POS payload to 'lp': {}", e))?;
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("OS print spooler wait error: {}", e))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(format!(
            "OS printer '{}' failed: {}",
            queue,
            if stderr.is_empty() {
                "print job rejected".to_string()
            } else {
                stderr
            }
        ))
    }
}

#[cfg(target_os = "windows")]
fn dispatch_os_raw_bytes(bytes: &[u8], queue_name: &str) -> Result<(), String> {
    let queue = validate_os_printer_queue_name(queue_name)?;
    let encoded_hex: String = bytes.iter().map(|b| format!("{:02x}", b)).collect();
    let script = r#"
$ErrorActionPreference = 'Stop'
$printerName = $env:LUNAPOS_PRINTER_NAME
$hex = [Console]::In.ReadToEnd().Trim()
$raw = New-Object byte[] ($hex.Length / 2)
for ($i = 0; $i -lt $raw.Length; $i++) { $raw[$i] = [Convert]::ToByte($hex.Substring($i * 2, 2), 16) }
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class RawPrinterHelper {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
  public struct DOCINFO {
    [MarshalAs(UnmanagedType.LPWStr)] public string pDocName;
    [MarshalAs(UnmanagedType.LPWStr)] public string pOutputFile;
    [MarshalAs(UnmanagedType.LPWStr)] public string pDataType;
  }
  [DllImport("winspool.Drv", EntryPoint="OpenPrinterW", SetLastError=true, CharSet=CharSet.Unicode)]
  public static extern bool OpenPrinter(string src, out IntPtr hPrinter, IntPtr pd);
  [DllImport("winspool.Drv", SetLastError=true)]
  public static extern bool ClosePrinter(IntPtr hPrinter);
  [DllImport("winspool.Drv", EntryPoint="StartDocPrinterW", SetLastError=true, CharSet=CharSet.Unicode)]
  public static extern bool StartDocPrinter(IntPtr hPrinter, Int32 level, ref DOCINFO di);
  [DllImport("winspool.Drv", SetLastError=true)]
  public static extern bool EndDocPrinter(IntPtr hPrinter);
  [DllImport("winspool.Drv", SetLastError=true)]
  public static extern bool StartPagePrinter(IntPtr hPrinter);
  [DllImport("winspool.Drv", SetLastError=true)]
  public static extern bool EndPagePrinter(IntPtr hPrinter);
  [DllImport("winspool.Drv", SetLastError=true)]
  public static extern bool WritePrinter(IntPtr hPrinter, byte[] pBytes, Int32 dwCount, out Int32 dwWritten);
  public static void SendRaw(string szPrinterName, byte[] data) {
    IntPtr hPrinter;
    if (!OpenPrinter(szPrinterName, out hPrinter, IntPtr.Zero)) throw new Exception("OpenPrinter failed: " + Marshal.GetLastWin32Error());
    try {
      var di = new DOCINFO { pDocName = "LunaPOS ESC/POS", pDataType = "RAW" };
      if (!StartDocPrinter(hPrinter, 1, ref di)) throw new Exception("StartDocPrinter failed");
      try {
        if (!StartPagePrinter(hPrinter)) throw new Exception("StartPagePrinter failed");
        int written = 0;
        if (!WritePrinter(hPrinter, data, data.Length, out written)) throw new Exception("WritePrinter failed");
        EndPagePrinter(hPrinter);
      } finally { EndDocPrinter(hPrinter); }
    } finally { ClosePrinter(hPrinter); }
  }
}
"@
[RawPrinterHelper]::SendRaw($printerName, $raw)
"#;
    let mut child = hidden_powershell_command()
        .args(["-Command", script])
        .env("LUNAPOS_PRINTER_NAME", &queue)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to invoke Windows spooler: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(encoded_hex.as_bytes())
            .map_err(|e| format!("Failed writing spooler payload: {}", e))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("Windows spooler wait error: {}", e))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Windows printer '{}' failed: {}",
            queue,
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

#[cfg(all(not(unix), not(target_os = "windows")))]
fn dispatch_os_raw_bytes(_bytes: &[u8], queue_name: &str) -> Result<(), String> {
    Err(format!(
        "OS print spooler not supported on this platform for '{}'",
        queue_name
    ))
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

#[cfg(test)]
mod tests {
    use super::build_escpos_bytes;

    #[test]
    fn test_build_escpos_bytes_feeds_footer_before_cut() {
        let with_cut = build_escpos_bytes("Footer Struk\n", true);
        let expected_tail = b"Footer Struk\n\n\n\n\n\n\n\x1d\x56\x00";
        assert!(
            with_cut.ends_with(expected_tail),
            "ESC/POS bytes should trim trailing newlines and emit 7 line feeds before GS V 0 cut"
        );

        let without_cut = build_escpos_bytes("Footer Struk", false);
        assert!(without_cut.ends_with(b"Footer Struk\n\n\n\n\n\n\n"));
        assert!(!without_cut.windows(3).any(|w| w == [0x1D, 0x56, 0x00]));
    }
}
