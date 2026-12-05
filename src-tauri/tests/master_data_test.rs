use std::sync::Arc;

use lunapos_lib::db::init::initialize_database;
use lunapos_lib::error::AppError;
use lunapos_lib::models::auth::DatabaseProfile;
use lunapos_lib::models::master::*;
use lunapos_lib::services::master_service::*;
use lunapos_lib::services::pos_service;
use rust_decimal_macros::dec;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection};
use uuid::Uuid;

async fn setup_test_db() -> (sqlx::PgPool, DatabaseProfile, String) {
    let test_db_name = format!("lunapos_test_m2_{}", Uuid::new_v4().simple());
    let profile = DatabaseProfile {
        id: Uuid::new_v4(),
        profile_name: "Test M2 Profile".to_string(),
        host: "127.0.0.1".to_string(),
        port: 5432,
        username: "LunaPOS".to_string(),
        password: "051120".to_string(),
        database_name: test_db_name.clone(),
    };

    let (pool, status) = initialize_database(&profile)
        .await
        .expect("Database initialization failed");

    assert!(status.database_created);
    assert_eq!(status.tables_migrated, 30);
    assert_eq!(status.views_migrated, 3);
    assert!(status.seeded);

    (pool, profile, test_db_name)
}

async fn teardown_test_db(pool: sqlx::PgPool, profile: DatabaseProfile, test_db_name: String) {
    pool.close().await;

    let system_opts = PgConnectOptions::new()
        .host(&profile.host)
        .port(profile.port)
        .username(&profile.username)
        .password(&profile.password)
        .database("postgres");

    if let Ok(mut sys_conn) = system_opts.connect().await {
        let drop_sql = format!("DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)", test_db_name);
        let _ = sqlx::query(&drop_sql).execute(&mut sys_conn).await;
        let _ = sys_conn.close().await;
    }
}

#[tokio::test]
async fn test_category_crud_and_integrity() {
    let (pool, profile, test_db_name) = setup_test_db().await;

    // 1. Create category
    let cat_input = CategoryInput {
        name: "Makanan Ringan".to_string(),
        description: Some("Keripik, biskuit, dan wafer".to_string()),
        is_active: Some(true),
    };
    let cat = category_create(&pool, cat_input).await.expect("Create category should succeed");
    assert_eq!(cat.name, "Makanan Ringan");
    assert_eq!(cat.description.as_deref(), Some("Keripik, biskuit, dan wafer"));
    assert!(cat.is_active);

    // 2. Reject duplicate category name
    let dup_input = CategoryInput {
        name: "makanan ringan".to_string(), // case insensitive check
        description: None,
        is_active: None,
    };
    let err = category_create(&pool, dup_input).await.unwrap_err();
    assert!(err.to_string().contains("already exists"));

    // 3. Update category
    let update_input = CategoryInput {
        name: "Snack & Makanan Ringan".to_string(),
        description: Some("Aneka snack lokal dan impor".to_string()),
        is_active: Some(true),
    };
    let updated = category_update(&pool, cat.id, update_input)
        .await
        .expect("Update category should succeed");
    assert_eq!(updated.name, "Snack & Makanan Ringan");

    // 4. List categories
    let list = category_list(&pool).await.expect("List categories should succeed");
    assert!(list.iter().any(|c| c.id == cat.id));

    // 5. Delete category (no products attached)
    category_delete(&pool, cat.id).await.expect("Delete category should succeed");

    // Verify deleted
    let after_delete = category_list(&pool).await.expect("List categories should succeed");
    assert!(!after_delete.iter().any(|c| c.id == cat.id));

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_unit_crud_and_validations() {
    let (pool, profile, test_db_name) = setup_test_db().await;

    // 1. Create valid units
    let unit_pcs = unit_create(&pool, UnitInput {
        name: "Pieces".to_string(),
        symbol: "Pcs".to_string(),
        measurement_type: "COUNT".to_string(),
        is_active: Some(true),
    })
    .await
    .expect("Create unit Pieces should succeed");
    assert_eq!(unit_pcs.symbol, "Pcs");

    let unit_pack = unit_create(&pool, UnitInput {
        name: "Paket".to_string(),
        symbol: "Pack".to_string(),
        measurement_type: "PACKAGING".to_string(),
        is_active: Some(true),
    })
    .await
    .expect("Create unit Pack should succeed");
    assert_eq!(unit_pack.symbol, "Pack");

    // 2. Reject invalid measurement type
    let invalid_type_input = UnitInput {
        name: "Meter".to_string(),
        symbol: "m".to_string(),
        measurement_type: "INVALID_TYPE".to_string(),
        is_active: None,
    };
    let err = unit_create(&pool, invalid_type_input).await.unwrap_err();
    assert!(err.to_string().contains("Invalid measurement type"));

    // 3. Reject duplicate symbol
    let dup_sym_input = UnitInput {
        name: "Pieces Clone".to_string(),
        symbol: "pcs".to_string(),
        measurement_type: "COUNT".to_string(),
        is_active: None,
    };
    let err_sym = unit_create(&pool, dup_sym_input).await.unwrap_err();
    assert!(err_sym.to_string().contains("already exists"));

    // 4. Update unit
    let updated = unit_update(&pool, unit_pack.id, UnitInput {
        name: "Paket Besar".to_string(),
        symbol: "Pack".to_string(),
        measurement_type: "PACKAGING".to_string(),
        is_active: Some(true),
    })
    .await
    .expect("Update unit should succeed");
    assert_eq!(updated.name, "Paket Besar");

    // 5. Delete unit
    unit_delete(&pool, unit_pack.id).await.expect("Delete unused unit should succeed");

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_storage_location_single_default_pos_transaction() {
    let (pool, profile, test_db_name) = setup_test_db().await;

    // 1. Initial seeded location should be "Toko Utama" with is_default_pos = true
    let locations = location_list(&pool).await.expect("Location list should succeed");
    assert!(!locations.is_empty());
    let default_pos = locations.iter().find(|l| l.is_default_pos).expect("Default POS must exist");
    assert_eq!(default_pos.name, "Toko Utama");

    // 2. Create second location without default POS
    let loc_gudang = location_create(&pool, StorageLocationInput {
        name: "Gudang Cadangan".to_string(),
        location: "Lantai 2 Ruang B".to_string(),
        description: Some("Penyimpanan cadangan".to_string()),
        is_default_pos: false,
        is_active: Some(true),
    })
    .await
    .expect("Create location should succeed");
    assert!(!loc_gudang.is_default_pos);

    // 3. Switch default POS to "Gudang Cadangan" via location_set_default_pos
    location_set_default_pos(&pool, loc_gudang.id).await.expect("Set default POS should succeed");

    // 4. Verify exactly ONE default POS exists
    let updated_list = location_list(&pool).await.expect("Location list should succeed");
    let default_count = updated_list.iter().filter(|l| l.is_default_pos).count();
    assert_eq!(default_count, 1, "Exactly one default POS location must be active");

    let new_default = updated_list.iter().find(|l| l.is_default_pos).unwrap();
    assert_eq!(new_default.id, loc_gudang.id);
    assert_eq!(new_default.name, "Gudang Cadangan");

    let old_default = updated_list.iter().find(|l| l.id == default_pos.id).unwrap();
    assert!(!old_default.is_default_pos, "Old default POS must be unset");

    // 5. Guard: Attempt to delete the active default POS location must be rejected
    let del_err = location_delete(&pool, loc_gudang.id).await.unwrap_err();
    assert!(del_err.to_string().contains("Cannot delete default POS storage location"));

    // 6. Guard: Attempt to unset default POS on the current default location via update must be rejected
    let unset_err = location_update(&pool, loc_gudang.id, StorageLocationInput {
        name: "Gudang Cadangan".to_string(),
        location: "Lantai 2 Ruang B".to_string(),
        description: None,
        is_default_pos: false,
        is_active: Some(true),
    })
    .await
    .unwrap_err();
    assert!(unset_err.to_string().contains("Cannot unset default POS storage location"));

    // 7. Reset default POS back to Toko Utama
    location_set_default_pos(&pool, default_pos.id).await.expect("Reset default POS should succeed");

    // 8. Now Gudang Cadangan can be safely deleted
    location_delete(&pool, loc_gudang.id).await.expect("Delete non-default location should succeed");

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_product_crud_with_chained_unit_conversions() {
    let (pool, profile, test_db_name) = setup_test_db().await;

    // 1. Seed category & units
    let category = category_create(&pool, CategoryInput {
        name: "Mie Instan".to_string(),
        description: Some("Kategori mie instan".to_string()),
        is_active: Some(true),
    })
    .await
    .expect("Category create should succeed");

    let u_pcs = unit_create(&pool, UnitInput {
        name: "Satuan Pcs".to_string(),
        symbol: "Pcs".to_string(),
        measurement_type: "COUNT".to_string(),
        is_active: Some(true),
    })
    .await
    .expect("Unit Pcs create should succeed");

    let u_pack = unit_create(&pool, UnitInput {
        name: "Satuan Pack".to_string(),
        symbol: "Pack".to_string(),
        measurement_type: "PACKAGING".to_string(),
        is_active: Some(true),
    })
    .await
    .expect("Unit Pack create should succeed");

    let u_dus = unit_create(&pool, UnitInput {
        name: "Satuan Dus".to_string(),
        symbol: "Dus".to_string(),
        measurement_type: "PACKAGING".to_string(),
        is_active: Some(true),
    })
    .await
    .expect("Unit Dus create should succeed");

    // 2. Product creation with chained conversions:
    // Pcs (base, 1)
    // Pack (10 Pcs -> factor_to_base 10)
    // Dus (12 Pack -> factor_to_base 120)
    let product_input = ProductCreateInput {
        sku: "INDOMIE-GOR-001".to_string(),
        name: "Indomie Goreng Original 85g".to_string(),
        description: Some("Mie goreng instan rasa original".to_string()),
        category_id: category.id,
        base_unit_id: u_pcs.id,
        min_stock_qty: dec!(20),
        min_stock_unit_id: u_pcs.id,
        reorder_point_qty: dec!(5),
        reorder_point_unit_id: u_dus.id,
        units: vec![
            ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: Some("89912340001".to_string()),
                selling_price: dec!(3500),
                is_base_unit: true,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: u_pack.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(10),
                barcode: Some("89912340010".to_string()),
                selling_price: dec!(34000),
                is_base_unit: false,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: u_dus.id,
                to_unit_id: u_pack.id,
                conversion_factor: dec!(12),
                barcode: Some("89912340120".to_string()),
                selling_price: dec!(390000),
                is_base_unit: false,
            },
        ],
    };

    let p_with_units = product_create(&pool, product_input).await.expect("Product create should succeed");
    assert_eq!(p_with_units.product.sku, "INDOMIE-GOR-001");
    assert_eq!(p_with_units.category_name, "Mie Instan");
    assert_eq!(p_with_units.base_unit_symbol, "Pcs");
    assert_eq!(p_with_units.units.len(), 3);

    let dus_unit = p_with_units.units.iter().find(|u| u.from_unit_id == u_dus.id).unwrap();
    assert_eq!(dus_unit.factor_to_base, dec!(120));
    assert_eq!(dus_unit.barcode.as_deref(), Some("89912340120"));

    let pack_unit = p_with_units.units.iter().find(|u| u.from_unit_id == u_pack.id).unwrap();
    assert_eq!(pack_unit.factor_to_base, dec!(10));

    let pcs_unit = p_with_units.units.iter().find(|u| u.from_unit_id == u_pcs.id).unwrap();
    assert_eq!(pcs_unit.factor_to_base, dec!(1));
    assert!(pcs_unit.is_base_unit);

    // 3. Test Barcode Uniqueness constraint: another product cannot use existing barcode
    let conflict_input = ProductCreateInput {
        sku: "INDOMIE-AYAM-001".to_string(),
        name: "Indomie Rasa Ayam Bawang".to_string(),
        description: None,
        category_id: category.id,
        base_unit_id: u_pcs.id,
        min_stock_qty: dec!(10),
        min_stock_unit_id: u_pcs.id,
        reorder_point_qty: dec!(2),
        reorder_point_unit_id: u_pcs.id,
        units: vec![ProductUnitInput {
            id: None,
            from_unit_id: u_pcs.id,
            to_unit_id: u_pcs.id,
            conversion_factor: dec!(1),
            barcode: Some("89912340001".to_string()), // duplicate barcode
            selling_price: dec!(3500),
            is_base_unit: true,
        }],
    };
    let barcode_err = product_create(&pool, conflict_input).await.unwrap_err();
    assert!(barcode_err.to_string().contains("already assigned to another product"));

    // 4. Test View Compatibility with v_low_stock_alerts
    // v_low_stock_alerts joins min_stock_unit_id and reorder_point_unit_id with product_units.
    // Confirm query succeeds and does not throw errors.
    let alert_count: i64 = sqlx::query_scalar("SELECT count(*) FROM v_low_stock_alerts WHERE product_id = $1")
        .bind(p_with_units.product.id)
        .fetch_one(&pool)
        .await
        .expect("Query v_low_stock_alerts should succeed");
    // Since current stock is 0 and min_stock_qty is 20, product should show up in low stock alerts
    assert_eq!(alert_count, 1, "Product should appear in v_low_stock_alerts");

    // 5. Test Product Update: modify price, add description
    let update_input = ProductUpdateInput {
        sku: "INDOMIE-GOR-001".to_string(),
        name: "Indomie Goreng Original 85g (Updated)".to_string(),
        description: Some("Deskripsi terupdate".to_string()),
        category_id: category.id,
        base_unit_id: u_pcs.id,
        min_stock_qty: dec!(25),
        min_stock_unit_id: u_pcs.id,
        reorder_point_qty: dec!(6),
        reorder_point_unit_id: u_dus.id,
        is_active: true,
        units: vec![
            ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: Some("89912340001".to_string()),
                selling_price: dec!(3600),
                is_base_unit: true,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: u_pack.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(10),
                barcode: Some("89912340010".to_string()),
                selling_price: dec!(35000),
                is_base_unit: false,
            },
            ProductUnitInput {
                id: None,
                from_unit_id: u_dus.id,
                to_unit_id: u_pack.id,
                conversion_factor: dec!(12),
                barcode: Some("89912340120".to_string()),
                selling_price: dec!(400000),
                is_base_unit: false,
            },
        ],
    };
    let updated_p = product_update(&pool, p_with_units.product.id, update_input)
        .await
        .expect("Product update should succeed");
    assert_eq!(updated_p.product.name, "Indomie Goreng Original 85g (Updated)");
    let updated_pcs = updated_p.units.iter().find(|u| u.from_unit_id == u_pcs.id).unwrap();
    assert_eq!(updated_pcs.selling_price, dec!(3600));

    // 6. Test Product Delete
    product_delete(&pool, p_with_units.product.id).await.expect("Product delete should succeed");

    // Verify deleted
    let prod_list = product_list(&pool).await.expect("Product list should succeed");
    assert!(!prod_list.iter().any(|p| p.product.id == p_with_units.product.id));

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_intra_product_barcode_swap_and_default_pos_boundaries() {
    let (pool, profile, test_db_name) = setup_test_db().await;

    // 1. Intra-product barcode swap in product_update
    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Minuman Swap".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Pcs Swap".to_string(),
            symbol: "PcsS".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_box = unit_create(
        &pool,
        UnitInput {
            name: "Box Swap".to_string(),
            symbol: "BoxS".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let created = product_create(
        &pool,
        ProductCreateInput {
            sku: "SWAP-001".to_string(),
            name: "Swap Drink".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(1),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(2),
            reorder_point_unit_id: u_pcs.id,
            units: vec![
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_pcs.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(1),
                    barcode: Some("BC-ALPHA".to_string()),
                    selling_price: dec!(5000),
                    is_base_unit: true,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_box.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(12),
                    barcode: Some("BC-BETA".to_string()),
                    selling_price: dec!(55000),
                    is_base_unit: false,
                },
            ],
        },
    )
    .await
    .unwrap();

    // Swap BC-ALPHA and BC-BETA between u_pcs and u_box
    let swapped = product_update(
        &pool,
        created.product.id,
        ProductUpdateInput {
            sku: "SWAP-001".to_string(),
            name: "Swap Drink".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(1),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(2),
            reorder_point_unit_id: u_pcs.id,
            is_active: true,
            units: vec![
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_pcs.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(1),
                    barcode: Some("BC-BETA".to_string()),
                    selling_price: dec!(5000),
                    is_base_unit: true,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_box.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(12),
                    barcode: Some("BC-ALPHA".to_string()),
                    selling_price: dec!(55000),
                    is_base_unit: false,
                },
            ],
        },
    )
    .await
    .expect("Intra-product barcode swap must succeed without unique index collision");

    let pcs_after = swapped.units.iter().find(|u| u.from_unit_id == u_pcs.id).unwrap();
    let box_after = swapped.units.iter().find(|u| u.from_unit_id == u_box.id).unwrap();
    assert_eq!(pcs_after.barcode.as_deref(), Some("BC-BETA"));
    assert_eq!(box_after.barcode.as_deref(), Some("BC-ALPHA"));

    // 2. Reject creating an inactive default POS location
    let create_inactive_def = location_create(
        &pool,
        StorageLocationInput {
            name: "Inactive Default".to_string(),
            location: "Rack Z".to_string(),
            description: None,
            is_default_pos: true,
            is_active: Some(false),
        },
    )
    .await;
    assert!(matches!(create_inactive_def, Err(AppError::Validation(_))));

    // 3. Reject deactivating the current default POS location via location_update
    let locs = location_list(&pool).await.unwrap();
    let def_loc = locs.iter().find(|l| l.is_default_pos).unwrap().clone();
    let deactivate_def = location_update(
        &pool,
        def_loc.id,
        StorageLocationInput {
            name: def_loc.name.clone(),
            location: def_loc.location.clone(),
            description: def_loc.description.clone(),
            is_default_pos: true,
            is_active: Some(false),
        },
    )
    .await;
    assert!(matches!(deactivate_def, Err(AppError::Validation(_))));

    // 4. Concurrent location_set_default_pos race must serialize cleanly
    let loc_b = location_create(
        &pool,
        StorageLocationInput {
            name: "Cabang B".to_string(),
            location: "Lt 1 B".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let loc_c = location_create(
        &pool,
        StorageLocationInput {
            name: "Cabang C".to_string(),
            location: "Lt 1 C".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let barrier = Arc::new(tokio::sync::Barrier::new(4));
    let mut handles = Vec::new();
    for target_id in [def_loc.id, loc_b.id, loc_c.id, loc_b.id] {
        let p = pool.clone();
        let b = barrier.clone();
        handles.push(tokio::spawn(async move {
            b.wait().await;
            location_set_default_pos(&p, target_id).await
        }));
    }

    for h in handles {
        h.await
            .expect("Task should not panic")
            .expect("Concurrent location_set_default_pos must not collide on unique index");
    }

    let final_locs = location_list(&pool).await.unwrap();
    let default_count = final_locs.iter().filter(|l| l.is_default_pos).count();
    assert_eq!(default_count, 1);

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_location_delete_vs_set_default_pos_concurrency_race() {
    let (pool, profile, test_db_name) = setup_test_db().await;

    for round in 0..10 {
        let target = location_create(
            &pool,
            StorageLocationInput {
                name: format!("Race Target {}", round),
                location: format!("Rack R-{}", round),
                description: None,
                is_default_pos: false,
                is_active: Some(true),
            },
        )
        .await
        .expect("Create race target location should succeed");

        let barrier = Arc::new(tokio::sync::Barrier::new(2));

        let p1 = pool.clone();
        let b1 = barrier.clone();
        let tid1 = target.id;
        let del_handle = tokio::spawn(async move {
            b1.wait().await;
            location_delete(&p1, tid1).await
        });

        let p2 = pool.clone();
        let b2 = barrier.clone();
        let tid2 = target.id;
        let set_handle = tokio::spawn(async move {
            b2.wait().await;
            location_set_default_pos(&p2, tid2).await
        });

        let del_res = del_handle.await.expect("delete task must not panic");
        let set_res = set_handle.await.expect("set_default_pos task must not panic");

        match (&del_res, &set_res) {
            (Ok(()), Err(AppError::NotFound(_))) => {
                // location_delete acquired lock first and deleted target; set_default_pos saw NotFound
            }
            (Err(AppError::Validation(_)), Ok(())) => {
                // location_set_default_pos acquired lock first and promoted target; delete rejected default POS
            }
            _ => {
                panic!(
                    "Round {}: unexpected race outcome: location_delete={:?}, location_set_default_pos={:?}",
                    round, del_res, set_res
                );
            }
        }

        let default_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM storage_locations WHERE is_default_pos = TRUE AND is_active = TRUE",
        )
        .fetch_one(&pool)
        .await
        .expect("Count query must succeed");
        assert_eq!(
            default_count, 1,
            "Round {}: must always have exactly 1 active default POS location",
            round
        );

        let default_pos = pos_service::get_default_pos_location(&pool).await;
        assert!(
            default_pos.is_ok(),
            "Round {}: pos_service::get_default_pos_location must succeed, got {:?}",
            round,
            default_pos
        );
    }

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_location_delete_fk_guards_return_validation_errors() {
    let (pool, profile, test_db_name) = setup_test_db().await;

    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin'")
        .fetch_one(&pool)
        .await
        .expect("Seeded admin user must exist");

    // 1. Location referenced by stock_receipts
    let loc_receipt = location_create(
        &pool,
        StorageLocationInput {
            name: "Gudang Receipt FK".to_string(),
            location: "Lt 1".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO stock_receipts (receipt_number, supplier_name, location_id, payment_type, created_by) VALUES ('REC-FK-001', 'Supplier Test', $1, 'CASH', $2)",
    )
    .bind(loc_receipt.id)
    .bind(admin_id)
    .execute(&pool)
    .await
    .unwrap();

    let err_receipt = location_delete(&pool, loc_receipt.id).await.unwrap_err();
    assert!(
        matches!(err_receipt, AppError::Validation(_)),
        "Expected AppError::Validation for stock_receipts FK, got {:?}",
        err_receipt
    );

    // 2. Location referenced by stock_issues
    let loc_issue = location_create(
        &pool,
        StorageLocationInput {
            name: "Gudang Issue FK".to_string(),
            location: "Lt 2".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO stock_issues (issue_number, location_id, reason, created_by) VALUES ('ISS-FK-001', $1, 'Damaged', $2)",
    )
    .bind(loc_issue.id)
    .bind(admin_id)
    .execute(&pool)
    .await
    .unwrap();

    let err_issue = location_delete(&pool, loc_issue.id).await.unwrap_err();
    assert!(
        matches!(err_issue, AppError::Validation(_)),
        "Expected AppError::Validation for stock_issues FK, got {:?}",
        err_issue
    );

    // 3. Location referenced by stock_adjustments
    let loc_adj = location_create(
        &pool,
        StorageLocationInput {
            name: "Gudang Adj FK".to_string(),
            location: "Lt 3".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO stock_adjustments (adjustment_number, location_id, reason, created_by) VALUES ('ADJ-FK-001', $1, 'Opname', $2)",
    )
    .bind(loc_adj.id)
    .bind(admin_id)
    .execute(&pool)
    .await
    .unwrap();

    let err_adj = location_delete(&pool, loc_adj.id).await.unwrap_err();
    assert!(
        matches!(err_adj, AppError::Validation(_)),
        "Expected AppError::Validation for stock_adjustments FK, got {:?}",
        err_adj
    );

    // 4. Locations referenced by stock_transfers (both from_location_id and to_location_id)
    let loc_from = location_create(
        &pool,
        StorageLocationInput {
            name: "Gudang Transfer From".to_string(),
            location: "Lt 4A".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let loc_to = location_create(
        &pool,
        StorageLocationInput {
            name: "Gudang Transfer To".to_string(),
            location: "Lt 4B".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO stock_transfers (transfer_number, from_location_id, to_location_id, created_by) VALUES ('TRF-FK-001', $1, $2, $3)",
    )
    .bind(loc_from.id)
    .bind(loc_to.id)
    .bind(admin_id)
    .execute(&pool)
    .await
    .unwrap();

    let err_from = location_delete(&pool, loc_from.id).await.unwrap_err();
    assert!(
        matches!(err_from, AppError::Validation(_)),
        "Expected AppError::Validation for stock_transfers from_location_id FK, got {:?}",
        err_from
    );

    let err_to = location_delete(&pool, loc_to.id).await.unwrap_err();
    assert!(
        matches!(err_to, AppError::Validation(_)),
        "Expected AppError::Validation for stock_transfers to_location_id FK, got {:?}",
        err_to
    );

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_product_create_optional_sku_autogenerates_prod_4digits() {
    let (pool, profile, test_db_name) = setup_test_db().await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Auto SKU Category".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Piece Auto".to_string(),
            symbol: "PcsA".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let created = product_create(
        &pool,
        ProductCreateInput {
            sku: "   ".to_string(),
            name: "Produk Tanpa SKU".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(1),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(2),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(10000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .expect("Creating a product with blank SKU should auto-generate Prod-####");

    assert!(
        created.product.sku.starts_with("Prod-"),
        "Generated SKU '{}' should start with 'Prod-'",
        created.product.sku
    );
    let suffix = &created.product.sku["Prod-".len()..];
    assert_eq!(suffix.len(), 4, "SKU suffix '{}' should be 4 digits", suffix);
    assert!(
        suffix.chars().all(|c| c.is_ascii_digit()),
        "SKU suffix '{}' should contain only ASCII digits",
        suffix
    );

    // Updating existing product with blank SKU remains rejected
    let update_err = product_update(
        &pool,
        created.product.id,
        ProductUpdateInput {
            sku: "   ".to_string(),
            name: "Produk Tanpa SKU".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(1),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(2),
            reorder_point_unit_id: u_pcs.id,
            is_active: true,
            units: vec![ProductUnitInput {
                id: Some(created.units[0].id),
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(10000),
                is_base_unit: true,
            }],
        },
    )
    .await;
    assert!(matches!(update_err, Err(AppError::Validation(_))));

    teardown_test_db(pool, profile, test_db_name).await;
}
