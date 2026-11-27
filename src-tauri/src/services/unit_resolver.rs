use std::collections::{HashMap, HashSet};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::master::{
    ProductUnitInput, ResolvedUnitOutput, UnitConversionInput,
};
use crate::services::validate_numeric_18_4;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedUnit {
    pub from_unit_id: Uuid,
    pub to_unit_id: Uuid,
    pub conversion_factor: Decimal,
    pub factor_to_base: Decimal,
    pub is_base_unit: bool,
}

/// Resolves and validates a list of UnitConversionInputs against the base unit.
/// Computes exact factor_to_base using rust_decimal::Decimal, detects circular loops,
/// and rejects disconnected units.
pub fn resolve_conversions(
    base_unit_id: Uuid,
    units: &[UnitConversionInput],
) -> Result<Vec<ResolvedUnitOutput>, AppError> {
    if units.is_empty() {
        return Err(AppError::Validation(
            "At least one unit (base unit) is required".to_string(),
        ));
    }

    // 1. Must have exactly one base unit row
    let base_units: Vec<_> = units.iter().filter(|u| u.is_base_unit).collect();
    if base_units.len() != 1 {
        return Err(AppError::Validation(format!(
            "Exactly one base unit required, found {}",
            base_units.len()
        )));
    }

    let base_unit = base_units[0];
    if base_unit.from_unit_id != base_unit_id || base_unit.to_unit_id != base_unit_id {
        return Err(AppError::Validation(
            "Base unit row must have from_unit_id == to_unit_id == product.base_unit_id".to_string(),
        ));
    }
    if base_unit.conversion_factor != Decimal::ONE {
        return Err(AppError::Validation(
            "Base unit conversion factor must be 1".to_string(),
        ));
    }

    // 2. Ensure unique from_unit_id
    let mut seen_from = HashSet::new();
    for u in units {
        if !seen_from.insert(u.from_unit_id) {
            return Err(AppError::Validation(format!(
                "Duplicate unit row for unit ID: {}",
                u.from_unit_id
            )));
        }
    }

    // 3. Build graph mapping: from_unit_id -> (to_unit_id, conversion_factor)
    let mut graph: HashMap<Uuid, (Uuid, Decimal)> = HashMap::new();
    for u in units {
        if !u.is_base_unit {
            if u.from_unit_id == u.to_unit_id {
                return Err(AppError::Validation(format!(
                    "Non-base unit ID {} cannot convert directly to itself",
                    u.from_unit_id
                )));
            }
            let conv_factor = u.conversion_factor.round_dp(4);
            if conv_factor <= Decimal::ZERO {
                return Err(AppError::Validation(format!(
                    "Conversion factor must be greater than 0 for unit ID: {}",
                    u.from_unit_id
                )));
            }
            validate_numeric_18_4(conv_factor, "Conversion factor")?;
            graph.insert(u.from_unit_id, (u.to_unit_id, conv_factor));
        }
    }

    // 4. Traverse each unit to base_unit_id
    let mut resolved = Vec::new();
    for u in units {
        if u.is_base_unit {
            resolved.push(ResolvedUnitOutput {
                from_unit_id: u.from_unit_id,
                to_unit_id: u.to_unit_id,
                conversion_factor: Decimal::ONE,
                factor_to_base: Decimal::ONE,
                is_base_unit: true,
            });
            continue;
        }

        let conv_factor = graph
            .get(&u.from_unit_id)
            .map(|&(_, f)| f)
            .unwrap_or_else(|| u.conversion_factor.round_dp(4));

        let mut current = u.from_unit_id;
        let mut factor_acc = Decimal::ONE;
        let mut visited = HashSet::new();
        visited.insert(current);

        while current != base_unit_id {
            match graph.get(&current) {
                Some(&(next, factor)) => {
                    if !visited.insert(next) {
                        return Err(AppError::Validation(format!(
                            "Circular loop detected in unit conversion involving unit ID: {}",
                            next
                        )));
                    }
                    factor_acc = factor_acc
                        .checked_mul(factor)
                        .ok_or_else(|| AppError::Validation("Conversion factor overflow".to_string()))?;
                    current = next;
                }
                None => {
                    return Err(AppError::Validation(format!(
                        "Unit ID {} does not resolve to base unit ID {}",
                        u.from_unit_id, base_unit_id
                    )));
                }
            }
        }

        let factor_to_base = factor_acc.round_dp(4);
        if factor_to_base <= Decimal::ZERO {
            return Err(AppError::Validation(format!(
                "Computed factor_to_base must be greater than 0 for unit ID: {}",
                u.from_unit_id
            )));
        }
        validate_numeric_18_4(factor_to_base, "Factor to base")?;

        resolved.push(ResolvedUnitOutput {
            from_unit_id: u.from_unit_id,
            to_unit_id: u.to_unit_id,
            conversion_factor: conv_factor,
            factor_to_base,
            is_base_unit: false,
        });
    }

    Ok(resolved)
}

/// Resolves ProductUnitInputs into ResolvedUnit objects.
pub fn resolve_and_validate_units(
    base_unit_id: Uuid,
    units: &[ProductUnitInput],
) -> Result<Vec<ResolvedUnit>, AppError> {
    let inputs: Vec<UnitConversionInput> = units
        .iter()
        .map(|u| UnitConversionInput {
            from_unit_id: u.from_unit_id,
            to_unit_id: u.to_unit_id,
            conversion_factor: u.conversion_factor,
            is_base_unit: u.is_base_unit,
        })
        .collect();

    let outputs = resolve_conversions(base_unit_id, &inputs)?;
    Ok(outputs
        .into_iter()
        .map(|o| ResolvedUnit {
            from_unit_id: o.from_unit_id,
            to_unit_id: o.to_unit_id,
            conversion_factor: o.conversion_factor,
            factor_to_base: o.factor_to_base,
            is_base_unit: o.is_base_unit,
        })
        .collect())
}

/// Validates that min_stock_unit_id and reorder_point_unit_id exist in the resolved unit set.
pub fn validate_stock_threshold_units(
    resolved_units: &[ResolvedUnit],
    min_stock_unit_id: Uuid,
    reorder_point_unit_id: Uuid,
) -> Result<(), AppError> {
    let unit_ids: HashSet<Uuid> = resolved_units.iter().map(|u| u.from_unit_id).collect();
    if !unit_ids.contains(&min_stock_unit_id) {
        return Err(AppError::Validation(format!(
            "min_stock_unit_id '{}' does not exist in the product's unit conversion graph",
            min_stock_unit_id
        )));
    }
    if !unit_ids.contains(&reorder_point_unit_id) {
        return Err(AppError::Validation(format!(
            "reorder_point_unit_id '{}' does not exist in the product's unit conversion graph",
            reorder_point_unit_id
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_single_base_unit() {
        let base_id = Uuid::new_v4();
        let units = vec![ProductUnitInput {
            id: None,
            from_unit_id: base_id,
            to_unit_id: base_id,
            conversion_factor: dec!(1),
            barcode: Some("BAR-BASE".to_string()),
            selling_price: dec!(1000),
            is_base_unit: true,
        }];

        let res = resolve_and_validate_units(base_id, &units).expect("Single base unit should resolve");
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].from_unit_id, base_id);
        assert_eq!(res[0].factor_to_base, dec!(1));
        assert!(res[0].is_base_unit);
    }

    #[test]
    fn test_two_hop_conversion() {
        let base_id = Uuid::new_v4();
        let pack_id = Uuid::new_v4();
        let dus_id = Uuid::new_v4();

        // 1 Pcs (base) = 1
        // 1 Pack = 10 Pcs (factor 10 -> base 10)
        // 1 Dus = 12 Pack (factor 12 -> base 120)
        let units = vec![
            ProductUnitInput {
                id: None,
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                barcode: Some("BAR-BASE".to_string()),
                selling_price: dec!(1000),
                is_base_unit: true,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: pack_id,
                to_unit_id: base_id,
                conversion_factor: dec!(10),
                barcode: Some("BAR-PACK".to_string()),
                selling_price: dec!(9500),
                is_base_unit: false,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: dus_id,
                to_unit_id: pack_id,
                conversion_factor: dec!(12),
                barcode: Some("BAR-DUS".to_string()),
                selling_price: dec!(110000),
                is_base_unit: false,
            },
        ];

        let resolved = resolve_and_validate_units(base_id, &units).expect("Resolution should succeed");
        assert_eq!(resolved.len(), 3);

        let dus_res = resolved.iter().find(|u| u.from_unit_id == dus_id).unwrap();
        assert_eq!(dus_res.factor_to_base, dec!(120));

        let pack_res = resolved.iter().find(|u| u.from_unit_id == pack_id).unwrap();
        assert_eq!(pack_res.factor_to_base, dec!(10));

        let base_res = resolved.iter().find(|u| u.from_unit_id == base_id).unwrap();
        assert_eq!(base_res.factor_to_base, dec!(1));
    }

    #[test]
    fn test_multi_branch_tree() {
        let base_id = Uuid::new_v4();
        let pack_id = Uuid::new_v4();
        let dus_id = Uuid::new_v4();
        let pallet_id = Uuid::new_v4();
        let bag_id = Uuid::new_v4();

        // Base: Pcs
        // Pack: 10 Pcs -> base 10
        // Dus: 12 Pack -> base 120
        // Pallet: 40 Dus -> base 4800
        // Bag: 5 Pcs -> base 5
        let units = vec![
            ProductUnitInput {
                id: None,
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(100),
                is_base_unit: true,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: pack_id,
                to_unit_id: base_id,
                conversion_factor: dec!(10),
                barcode: None,
                selling_price: dec!(950),
                is_base_unit: false,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: dus_id,
                to_unit_id: pack_id,
                conversion_factor: dec!(12),
                barcode: None,
                selling_price: dec!(11000),
                is_base_unit: false,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: pallet_id,
                to_unit_id: dus_id,
                conversion_factor: dec!(40),
                barcode: None,
                selling_price: dec!(420000),
                is_base_unit: false,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: bag_id,
                to_unit_id: base_id,
                conversion_factor: dec!(5),
                barcode: None,
                selling_price: dec!(490),
                is_base_unit: false,
            },
        ];

        let resolved = resolve_and_validate_units(base_id, &units).expect("Multi-branch tree should resolve");
        assert_eq!(resolved.len(), 5);

        let pallet_res = resolved.iter().find(|u| u.from_unit_id == pallet_id).unwrap();
        assert_eq!(pallet_res.factor_to_base, dec!(4800));

        let bag_res = resolved.iter().find(|u| u.from_unit_id == bag_id).unwrap();
        assert_eq!(bag_res.factor_to_base, dec!(5));
    }

    #[test]
    fn test_cycle_two_nodes() {
        let base_id = Uuid::new_v4();
        let unit_a = Uuid::new_v4();
        let unit_b = Uuid::new_v4();

        let units = vec![
            ProductUnitInput {
                id: None,
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: unit_a,
                to_unit_id: unit_b,
                conversion_factor: dec!(2),
                barcode: None,
                selling_price: dec!(2000),
                is_base_unit: false,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: unit_b,
                to_unit_id: unit_a,
                conversion_factor: dec!(3),
                barcode: None,
                selling_price: dec!(3000),
                is_base_unit: false,
            },
        ];

        let err = resolve_and_validate_units(base_id, &units).unwrap_err();
        assert!(err.to_string().contains("Circular loop detected"));
    }

    #[test]
    fn test_cycle_three_nodes() {
        let base_id = Uuid::new_v4();
        let unit_a = Uuid::new_v4();
        let unit_b = Uuid::new_v4();
        let unit_c = Uuid::new_v4();

        let units = vec![
            ProductUnitInput {
                id: None,
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: unit_a,
                to_unit_id: unit_b,
                conversion_factor: dec!(2),
                barcode: None,
                selling_price: dec!(2000),
                is_base_unit: false,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: unit_b,
                to_unit_id: unit_c,
                conversion_factor: dec!(3),
                barcode: None,
                selling_price: dec!(3000),
                is_base_unit: false,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: unit_c,
                to_unit_id: unit_a,
                conversion_factor: dec!(4),
                barcode: None,
                selling_price: dec!(4000),
                is_base_unit: false,
            },
        ];

        let err = resolve_and_validate_units(base_id, &units).unwrap_err();
        assert!(err.to_string().contains("Circular loop detected"));
    }

    #[test]
    fn test_self_loop_non_base() {
        let base_id = Uuid::new_v4();
        let unit_a = Uuid::new_v4();

        let units = vec![
            ProductUnitInput {
                id: None,
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: unit_a,
                to_unit_id: unit_a,
                conversion_factor: dec!(2),
                barcode: None,
                selling_price: dec!(2000),
                is_base_unit: false,
            },
        ];

        let err = resolve_and_validate_units(base_id, &units).unwrap_err();
        assert!(err.to_string().contains("cannot convert directly to itself"));
    }

    #[test]
    fn test_disconnected_unit() {
        let base_id = Uuid::new_v4();
        let unit_a = Uuid::new_v4();
        let disconnected_id = Uuid::new_v4();

        let units = vec![
            ProductUnitInput {
                id: None,
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: unit_a,
                to_unit_id: disconnected_id,
                conversion_factor: dec!(5),
                barcode: None,
                selling_price: dec!(5000),
                is_base_unit: false,
            },
        ];

        let err = resolve_and_validate_units(base_id, &units).unwrap_err();
        assert!(err.to_string().contains("does not resolve to base unit ID"));
    }

    #[test]
    fn test_no_base_unit() {
        let base_id = Uuid::new_v4();
        let unit_a = Uuid::new_v4();

        let units = vec![ProductUnitInput {
            id: None,
            from_unit_id: unit_a,
            to_unit_id: base_id,
            conversion_factor: dec!(5),
            barcode: None,
            selling_price: dec!(5000),
            is_base_unit: false,
        }];

        let err = resolve_and_validate_units(base_id, &units).unwrap_err();
        assert!(err.to_string().contains("Exactly one base unit required, found 0"));
    }

    #[test]
    fn test_multiple_base_units() {
        let base_id = Uuid::new_v4();
        let other_id = Uuid::new_v4();

        let units = vec![
            ProductUnitInput {
                id: None,
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: other_id,
                to_unit_id: other_id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(2000),
                is_base_unit: true,
            },
        ];

        let err = resolve_and_validate_units(base_id, &units).unwrap_err();
        assert!(err.to_string().contains("Exactly one base unit required, found 2"));
    }

    #[test]
    fn test_invalid_base_unit_factors() {
        let base_id = Uuid::new_v4();
        let other_id = Uuid::new_v4();

        // from != to
        let units_mismatch = vec![ProductUnitInput {
            id: None,
            from_unit_id: base_id,
            to_unit_id: other_id,
            conversion_factor: dec!(1),
            barcode: None,
            selling_price: dec!(1000),
            is_base_unit: true,
        }];
        assert!(resolve_and_validate_units(base_id, &units_mismatch).is_err());

        // factor != 1
        let units_bad_factor = vec![ProductUnitInput {
            id: None,
            from_unit_id: base_id,
            to_unit_id: base_id,
            conversion_factor: dec!(2),
            barcode: None,
            selling_price: dec!(1000),
            is_base_unit: true,
        }];
        assert!(resolve_and_validate_units(base_id, &units_bad_factor).is_err());
    }

    #[test]
    fn test_zero_or_negative_factor() {
        let base_id = Uuid::new_v4();
        let unit_a = Uuid::new_v4();

        let units = vec![
            ProductUnitInput {
                id: None,
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: unit_a,
                to_unit_id: base_id,
                conversion_factor: dec!(0),
                barcode: None,
                selling_price: dec!(2000),
                is_base_unit: false,
            },
        ];

        let err = resolve_and_validate_units(base_id, &units).unwrap_err();
        assert!(err.to_string().contains("Conversion factor must be greater than 0"));
    }

    #[test]
    fn test_duplicate_from_unit() {
        let base_id = Uuid::new_v4();
        let unit_a = Uuid::new_v4();

        let units = vec![
            ProductUnitInput {
                id: None,
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: unit_a,
                to_unit_id: base_id,
                conversion_factor: dec!(5),
                barcode: None,
                selling_price: dec!(2000),
                is_base_unit: false,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: unit_a,
                to_unit_id: base_id,
                conversion_factor: dec!(10),
                barcode: None,
                selling_price: dec!(3000),
                is_base_unit: false,
            },
        ];

        let err = resolve_and_validate_units(base_id, &units).unwrap_err();
        assert!(err.to_string().contains("Duplicate unit row for unit ID"));
    }

    #[test]
    fn test_threshold_units_success() {
        let base_id = Uuid::new_v4();
        let pack_id = Uuid::new_v4();

        let resolved = vec![
            ResolvedUnit {
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                factor_to_base: dec!(1),
                is_base_unit: true,
            },
            ResolvedUnit {
                from_unit_id: pack_id,
                to_unit_id: base_id,
                conversion_factor: dec!(10),
                factor_to_base: dec!(10),
                is_base_unit: false,
            },
        ];

        assert!(validate_stock_threshold_units(&resolved, base_id, pack_id).is_ok());
    }

    #[test]
    fn test_threshold_units_missing() {
        let base_id = Uuid::new_v4();
        let pack_id = Uuid::new_v4();
        let unknown_id = Uuid::new_v4();

        let resolved = vec![
            ResolvedUnit {
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                factor_to_base: dec!(1),
                is_base_unit: true,
            },
            ResolvedUnit {
                from_unit_id: pack_id,
                to_unit_id: base_id,
                conversion_factor: dec!(10),
                factor_to_base: dec!(10),
                is_base_unit: false,
            },
        ];

        let err = validate_stock_threshold_units(&resolved, unknown_id, pack_id).unwrap_err();
        assert!(err.to_string().contains("min_stock_unit_id"));

        let err2 = validate_stock_threshold_units(&resolved, base_id, unknown_id).unwrap_err();
        assert!(err2.to_string().contains("reorder_point_unit_id"));
    }

    #[test]
    fn test_conversion_preview_endpoint() {
        let base_id = Uuid::new_v4();
        let pack_id = Uuid::new_v4();

        let inputs = vec![
            UnitConversionInput {
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                is_base_unit: true,
            },
            UnitConversionInput {
                from_unit_id: pack_id,
                to_unit_id: base_id,
                conversion_factor: dec!(10),
                is_base_unit: false,
            },
        ];

        let outputs = resolve_conversions(base_id, &inputs).expect("Preview should succeed");
        assert_eq!(outputs.len(), 2);
        assert_eq!(outputs[0].factor_to_base, dec!(1));
        assert_eq!(outputs[1].factor_to_base, dec!(10));
    }

    #[test]
    fn test_sub_4dp_factor_rounding_to_zero_and_numeric_18_4_overflow_rejected() {
        let base_id = Uuid::new_v4();
        let unit_a = Uuid::new_v4();
        let unit_b = Uuid::new_v4();

        // Direct conversion_factor 0.00004 rounds to 0.0000 -> rejected
        let sub_direct = vec![
            UnitConversionInput {
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                is_base_unit: true,
            },
            UnitConversionInput {
                from_unit_id: unit_a,
                to_unit_id: base_id,
                conversion_factor: dec!(0.00004),
                is_base_unit: false,
            },
        ];
        let err_direct = resolve_conversions(base_id, &sub_direct).unwrap_err();
        assert!(matches!(err_direct, AppError::Validation(_)));

        // Chained factor_to_base: 0.01 * 0.001 = 0.00001 -> rounds to 0.0000 -> rejected
        let sub_chained = vec![
            UnitConversionInput {
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                is_base_unit: true,
            },
            UnitConversionInput {
                from_unit_id: unit_a,
                to_unit_id: base_id,
                conversion_factor: dec!(0.01),
                is_base_unit: false,
            },
            UnitConversionInput {
                from_unit_id: unit_b,
                to_unit_id: unit_a,
                conversion_factor: dec!(0.001),
                is_base_unit: false,
            },
        ];
        let err_chained = resolve_conversions(base_id, &sub_chained).unwrap_err();
        assert!(matches!(err_chained, AppError::Validation(_)));

        // Direct conversion_factor exceeding NUMERIC(18,4) max (99_999_999_999_999.9999)
        let overflow_direct = vec![
            UnitConversionInput {
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                is_base_unit: true,
            },
            UnitConversionInput {
                from_unit_id: unit_a,
                to_unit_id: base_id,
                conversion_factor: dec!(100_000_000_000_000),
                is_base_unit: false,
            },
        ];
        let err_ovf_direct = resolve_conversions(base_id, &overflow_direct).unwrap_err();
        assert!(matches!(err_ovf_direct, AppError::Validation(_)));

        // Chained factor_to_base exceeding NUMERIC(18,4) max
        let overflow_chained = vec![
            UnitConversionInput {
                from_unit_id: base_id,
                to_unit_id: base_id,
                conversion_factor: dec!(1),
                is_base_unit: true,
            },
            UnitConversionInput {
                from_unit_id: unit_a,
                to_unit_id: base_id,
                conversion_factor: dec!(10_000_000_000),
                is_base_unit: false,
            },
            UnitConversionInput {
                from_unit_id: unit_b,
                to_unit_id: unit_a,
                conversion_factor: dec!(10_000),
                is_base_unit: false,
            },
        ];
        let err_ovf_chained = resolve_conversions(base_id, &overflow_chained).unwrap_err();
        assert!(matches!(err_ovf_chained, AppError::Validation(_)));
    }
}
