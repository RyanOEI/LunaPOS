pub mod ar_ap_service;
pub mod auth_service;
pub mod excel_exporter;
pub mod fifo;
pub mod hardware;
pub mod master_service;
pub mod pos_service;
pub mod rbac_service;
pub mod report_service;
pub mod unit_resolver;
pub mod warehouse_service;

use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::error::AppError;

pub(crate) const MAX_NUMERIC_18_4: Decimal = dec!(99_999_999_999_999.9999);
pub(crate) const MAX_NUMERIC_18_2: Decimal = dec!(9_999_999_999_999_999.99);

pub(crate) fn validate_numeric_18_4(val: Decimal, label: &str) -> Result<Decimal, AppError> {
    if val.abs() > MAX_NUMERIC_18_4 {
        return Err(AppError::Validation(format!(
            "{} exceeds maximum allowed NUMERIC(18,4) limit ({})",
            label, MAX_NUMERIC_18_4
        )));
    }
    Ok(val)
}

pub(crate) fn validate_numeric_18_2(val: Decimal, label: &str) -> Result<Decimal, AppError> {
    if val.abs() > MAX_NUMERIC_18_2 {
        return Err(AppError::Validation(format!(
            "{} exceeds maximum allowed NUMERIC(18,2) limit ({})",
            label, MAX_NUMERIC_18_2
        )));
    }
    Ok(val)
}

pub(crate) fn checked_mul_dec(a: Decimal, b: Decimal, label: &str) -> Result<Decimal, AppError> {
    a.checked_mul(b)
        .ok_or_else(|| AppError::Validation(format!("{} arithmetic overflow", label)))
}

pub(crate) fn checked_add_dec(a: Decimal, b: Decimal, label: &str) -> Result<Decimal, AppError> {
    a.checked_add(b)
        .ok_or_else(|| AppError::Validation(format!("{} arithmetic overflow", label)))
}

pub(crate) fn checked_div_dec(a: Decimal, b: Decimal, label: &str) -> Result<Decimal, AppError> {
    a.checked_div(b)
        .ok_or_else(|| AppError::Validation(format!("{} arithmetic overflow or division by zero", label)))
}

pub fn escape_ilike(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

pub(crate) fn validate_max_chars(val: &str, max_chars: usize, label: &str) -> Result<(), AppError> {
    if val.chars().count() > max_chars {
        return Err(AppError::Validation(format!(
            "{} must not exceed {} characters",
            label, max_chars
        )));
    }
    Ok(())
}
