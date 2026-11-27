use chrono::Utc;
use rust_decimal_macros::dec;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions, Connection, PgPool};
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHasher, SaltString},
    Argon2,
};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::auth::{AppInitStatus, DatabaseProfile};

const MIGRATION_001: &str = include_str!("migrations/001_initial_schema.sql");
const MIGRATION_002: &str = include_str!("migrations/002_views.sql");

pub async fn initialize_database(profile: &DatabaseProfile) -> Result<(PgPool, AppInitStatus), AppError> {
    // 1. Validate database name to prevent SQL injection in identifier
    if profile.database_name.is_empty()
        || profile.database_name.len() > 63
        || !profile
            .database_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(AppError::Validation(format!(
            "Invalid database name '{}': must be 1-63 ASCII alphanumeric or underscore characters",
            profile.database_name
        )));
    }

    // 2. Connect to system 'postgres' database
    let system_opts = PgConnectOptions::new()
        .host(&profile.host)
        .port(profile.port)
        .username(&profile.username)
        .password(&profile.password)
        .database("postgres");

    let mut system_conn = system_opts.connect().await.map_err(|e| {
        AppError::Database(format!("Failed to connect to PostgreSQL server at {}:{}: {}", profile.host, profile.port, e))
    })?;

    // 3. Check if target database exists
    let db_exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_database WHERE datname = $1)")
        .bind(&profile.database_name)
        .fetch_one(&mut system_conn)
        .await
        .map_err(|e| AppError::Database(format!("Error querying pg_database: {}", e)))?;

    let mut database_created = false;
    if !db_exists {
        let create_db_sql = format!("CREATE DATABASE \"{}\"", profile.database_name);
        sqlx::query(&create_db_sql)
            .execute(&mut system_conn)
            .await
            .map_err(|e| AppError::Database(format!("Failed to create database '{}': {}", profile.database_name, e)))?;
        database_created = true;
    }

    let _ = system_conn.close().await;

    // 4. Connect to target database with connection pool
    let app_db_opts = PgConnectOptions::new()
        .host(&profile.host)
        .port(profile.port)
        .username(&profile.username)
        .password(&profile.password)
        .database(&profile.database_name);

    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect_with(app_db_opts)
        .await
        .map_err(|e| AppError::Database(format!("Failed to connect to database '{}': {}", profile.database_name, e)))?;

    // 5. Run idempotent DDL migrations
    sqlx::raw_sql(MIGRATION_001)
        .execute(&pool)
        .await
        .map_err(|e| AppError::Database(format!("Failed executing migration 001_initial_schema: {}", e)))?;

    sqlx::raw_sql(MIGRATION_002)
        .execute(&pool)
        .await
        .map_err(|e| AppError::Database(format!("Failed executing migration 002_views: {}", e)))?;

    // 6. Idempotently seed system data
    seed_system_data(&pool).await?;

    let status = AppInitStatus {
        database_created,
        tables_migrated: 30,
        views_migrated: 3,
        seeded: true,
        connected_at: Utc::now().to_rfc3339(),
    };

    Ok((pool, status))
}

async fn seed_system_data(pool: &PgPool) -> Result<(), AppError> {
    let mut tx = pool.begin().await?;

    // A. Seed Super Admin Role
    let role_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO roles (name, description, is_system)
        VALUES ('Super Admin', 'Full system access and superuser privileges', TRUE)
        ON CONFLICT (name) DO UPDATE SET is_system = TRUE
        RETURNING id
        "#,
    )
    .fetch_one(&mut *tx)
    .await?;

    // B. Seed 22 Granular Permissions (matching E2E DDL specification)
    let permissions = [
        ("rbac.view", "RBAC", "View roles and permissions"),
        ("rbac.manage", "RBAC", "Manage roles and permissions"),
        ("users.view", "USERS", "View users"),
        ("users.manage", "USERS", "Manage users and passwords"),
        ("master.view", "MASTER_DATA", "View master data"),
        ("master.manage", "MASTER_DATA", "Manage categories, units, products, locations"),
        ("inventory.view", "INVENTORY", "View stock and batches"),
        ("inventory.receipt", "INVENTORY", "Create stock receipts"),
        ("inventory.issue", "INVENTORY", "Create stock issues"),
        ("inventory.adjust", "INVENTORY", "Create stock adjustments"),
        ("inventory.transfer", "INVENTORY", "Create stock transfers"),
        ("pos.access", "POS", "Access POS screen and checkout"),
        ("pos.discount", "POS", "Apply item or invoice discounts"),
        ("pos.void", "POS", "Void completed sales"),
        ("ar_ap.view", "AR_AP", "View accounts payable and receivable"),
        ("ar_ap.manage", "AR_AP", "Manage manual AR/AP entries"),
        ("ar_ap.pay", "AR_AP", "Record debt settlements and installments"),
        ("reports.view", "REPORTS", "View business reports"),
        ("reports.export", "REPORTS", "Export reports to Excel"),
        ("audit.view", "AUDIT", "View audit trail logs"),
        ("settings.manage", "SETTINGS", "Manage store profile and tax"),
        ("hardware.manage", "HARDWARE", "Configure POS printer and drawer"),
    ];

    // Remove legacy coarse module-level codes if upgrading an existing database
    sqlx::query(
        r#"
        DELETE FROM permissions
        WHERE code IN ('RBAC', 'USERS', 'MASTER_DATA', 'INVENTORY', 'POS', 'AR_AP', 'REPORTS', 'AUDIT', 'SETTINGS', 'HARDWARE')
        "#,
    )
    .execute(&mut *tx)
    .await?;

    for (code, module, desc) in permissions {
        let perm_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO permissions (code, module, description)
            VALUES ($1, $2, $3)
            ON CONFLICT (code) DO UPDATE SET module = $2, description = $3
            RETURNING id
            "#,
        )
        .bind(code)
        .bind(module)
        .bind(desc)
        .fetch_one(&mut *tx)
        .await?;

        // Assign permission to Super Admin
        sqlx::query(
            r#"
            INSERT INTO role_permissions (role_id, permission_id)
            VALUES ($1, $2)
            ON CONFLICT (role_id, permission_id) DO NOTHING
            "#,
        )
        .bind(role_id)
        .bind(perm_id)
        .execute(&mut *tx)
        .await?;
    }

    // C. Seed Default Admin User
    let admin_exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE username = 'admin')")
        .fetch_one(&mut *tx)
        .await?;

    if !admin_exists {
        let salt = SaltString::generate(&mut OsRng);
        let argon2 = Argon2::default();
        let password_hash = argon2
            .hash_password(b"admin123", &salt)
            .map_err(|e| AppError::Crypto(format!("Failed to hash default password: {}", e)))?
            .to_string();

        sqlx::query(
            r#"
            INSERT INTO users (username, full_name, email, password_hash, role_id, is_active, must_change_password)
            VALUES ('admin', 'Super Administrator', 'admin@lunapos.local', $1, $2, TRUE, TRUE)
            "#,
        )
        .bind(&password_hash)
        .bind(role_id)
        .execute(&mut *tx)
        .await?;
    }

    // D. Seed Initial Store Settings
    let settings_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM store_settings")
        .fetch_one(&mut *tx)
        .await?;

    if settings_count == 0 {
        sqlx::query(
            r#"
            INSERT INTO store_settings (
                store_name, store_address, store_phone, tax_rate_percent,
                currency_code, receipt_header, receipt_footer
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
        )
        .bind("LunaPOS Store")
        .bind("Jl. Jenderal Sudirman No. 123, Jakarta")
        .bind("0812-3456-7890")
        .bind(dec!(11.00))
        .bind("IDR")
        .bind("LunaPOS Retail Store\nJl. Jenderal Sudirman No. 123, Jakarta\nTelp: 0812-3456-7890")
        .bind("Terima Kasih Atas Kunjungan Anda\nBarang yang sudah dibeli tidak dapat ditukar")
        .execute(&mut *tx)
        .await?;
    }

    // E. Seed Default Location ('Toko Utama' with is_default_pos = TRUE)
    let default_pos_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM storage_locations WHERE is_default_pos = TRUE)"
    )
    .fetch_one(&mut *tx)
    .await?;

    if !default_pos_exists {
        sqlx::query(
            r#"
            INSERT INTO storage_locations (name, location, description, is_default_pos, is_active)
            VALUES ($1, $2, $3, TRUE, TRUE)
            ON CONFLICT (name) DO UPDATE SET is_default_pos = TRUE, is_active = TRUE
            "#,
        )
        .bind("Toko Utama")
        .bind("Gudang & Display Utama")
        .bind("Lokasi kasir default toko")
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::auth::{ChangePasswordRequest, LoginRequest};
    use crate::services::auth_service::{change_password, login};

    #[tokio::test]
    async fn test_auto_initialization_and_auth_workflow() {
        let test_db_name = format!("lunapos_test_init_{}", Uuid::new_v4().simple());
        let profile = DatabaseProfile {
            id: Uuid::new_v4(),
            profile_name: "Test Profile".to_string(),
            host: "127.0.0.1".to_string(),
            port: 5432,
            username: "LunaPOS".to_string(),
            password: "051120".to_string(),
            database_name: test_db_name.clone(),
        };

        // 1. Run auto-initialization
        let (pool, status) = initialize_database(&profile)
            .await
            .expect("Database initialization should succeed");

        assert!(status.database_created);
        assert_eq!(status.tables_migrated, 30);
        assert_eq!(status.views_migrated, 3);
        assert!(status.seeded);

        // 2. Verify all 30 tables exist
        let table_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'public' AND table_type = 'BASE TABLE'"
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(table_count, 30, "Expected exactly 30 base tables");

        // 3. Verify all 3 views exist
        let view_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.views WHERE table_schema = 'public'"
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(view_count, 3, "Expected exactly 3 views");

        // 4. Verify Super Admin role and 22 permissions seeded
        let super_admin_role_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM roles WHERE name = 'Super Admin' AND is_system = TRUE"
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(super_admin_role_count, 1);

        let perm_count: i64 = sqlx::query_scalar("SELECT count(*) FROM permissions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(perm_count, 22);

        let role_perm_count: i64 = sqlx::query_scalar("SELECT count(*) FROM role_permissions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(role_perm_count, 22);

        // 5. Verify default store settings
        let store_name: String = sqlx::query_scalar("SELECT store_name FROM store_settings LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(store_name, "LunaPOS Store");

        // 6. Verify default location
        let def_loc_name: String = sqlx::query_scalar(
            "SELECT name FROM storage_locations WHERE is_default_pos = TRUE"
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(def_loc_name, "Toko Utama");

        // 7. Verify login with default admin credentials
        let login_req = LoginRequest {
            username: "admin".to_string(),
            password: "admin123".to_string(),
        };
        let session = login(&pool, login_req).await.expect("Login should succeed");
        assert_eq!(session.username, "admin");
        assert_eq!(session.role_name, "Super Admin");
        assert!(session.must_change_password);
        assert_eq!(session.permissions.len(), 22);

        // 8. Verify audit log was recorded for login
        let audit_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit_logs WHERE action = 'LOGIN' AND username = 'admin'"
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(audit_count >= 1);

        // 9. Change password
        let change_req = ChangePasswordRequest {
            current_password: "admin123".to_string(),
            new_password: "NewPassword2026!".to_string(),
        };
        change_password(&pool, session.user_id, change_req)
            .await
            .expect("Password change should succeed");

        // 10. Old password should now fail
        let fail_req = LoginRequest {
            username: "admin".to_string(),
            password: "admin123".to_string(),
        };
        assert!(login(&pool, fail_req).await.is_err());

        // 11. New password should succeed, and must_change_password should be false
        let ok_req = LoginRequest {
            username: "admin".to_string(),
            password: "NewPassword2026!".to_string(),
        };
        let new_session = login(&pool, ok_req).await.expect("Login with new password should succeed");
        assert!(!new_session.must_change_password);

        // 12. Cleanup: close pool and drop test database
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
    async fn test_initialize_database_rejects_empty_and_oversized_database_names() {
        for bad_name in ["", "   ", &"a".repeat(64), "bad-name!"] {
            let profile = DatabaseProfile {
                id: Uuid::new_v4(),
                profile_name: "Bad DB".to_string(),
                host: "127.0.0.1".to_string(),
                port: 5432,
                username: "LunaPOS".to_string(),
                password: "051120".to_string(),
                database_name: bad_name.to_string(),
            };
            let res = initialize_database(&profile).await;
            assert!(
                matches!(res, Err(AppError::Validation(_))),
                "Database name '{}' should be rejected with AppError::Validation",
                bad_name
            );
        }
    }
}
