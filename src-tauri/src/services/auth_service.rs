use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use chrono::Utc;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::auth::{AuthSession, ChangePasswordRequest, LoginRequest};

pub async fn login(pool: &PgPool, req: LoginRequest) -> Result<AuthSession, AppError> {
    // 1. Fetch user by username
    let user_row = sqlx::query(
        r#"
        SELECT id, username, full_name, password_hash, role_id, is_active, must_change_password
        FROM users
        WHERE username = $1
        "#,
    )
    .bind(&req.username)
    .fetch_optional(pool)
    .await?;

    let row = match user_row {
        Some(r) => r,
        None => return Err(AppError::Auth("Username atau password salah".to_string())),
    };

    let is_active: bool = row.get("is_active");
    if !is_active {
        return Err(AppError::Auth("Akun Anda telah dinonaktifkan. Hubungi administrator.".to_string()));
    }

    let password_hash: String = row.get("password_hash");
    let parsed_hash = PasswordHash::new(&password_hash)
        .map_err(|e| AppError::Auth(format!("Format password hash tidak valid: {}", e)))?;

    Argon2::default()
        .verify_password(req.password.as_bytes(), &parsed_hash)
        .map_err(|_| AppError::Auth("Username atau password salah".to_string()))?;

    let user_id: Uuid = row.get("id");
    let username: String = row.get("username");
    let full_name: String = row.get("full_name");
    let role_id: Uuid = row.get("role_id");
    let must_change_password: bool = row.get("must_change_password");

    // 2. Fetch role name
    let role_name: String = sqlx::query_scalar("SELECT name FROM roles WHERE id = $1")
        .bind(role_id)
        .fetch_one(pool)
        .await
        .unwrap_or_else(|_| "User".to_string());

    // 3. Fetch permissions
    let permissions: Vec<String> = sqlx::query_scalar(
        r#"
        SELECT p.code
        FROM permissions p
        JOIN role_permissions rp ON rp.permission_id = p.id
        WHERE rp.role_id = $1
        ORDER BY p.code ASC
        "#,
    )
    .bind(role_id)
    .fetch_all(pool)
    .await?;

    // 4. Update last_login_at
    let now = Utc::now();
    let _ = sqlx::query("UPDATE users SET last_login_at = $1 WHERE id = $2")
        .bind(now)
        .bind(user_id)
        .execute(pool)
        .await;

    // 5. Audit log
    let meta = serde_json::json!({
        "login_at": now.to_rfc3339(),
        "role": role_name,
    });

    let _ = sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, metadata)
        VALUES ($1, $2, 'LOGIN', 'users', $3, $4)
        "#,
    )
    .bind(user_id)
    .bind(&username)
    .bind(user_id.to_string())
    .bind(meta)
    .execute(pool)
    .await;

    Ok(AuthSession {
        user_id,
        username,
        full_name,
        role_id,
        role_name,
        permissions,
        must_change_password,
    })
}

pub async fn change_password(pool: &PgPool, user_id: Uuid, req: ChangePasswordRequest) -> Result<(), AppError> {
    if req.new_password.len() < 6 {
        return Err(AppError::Validation("Password baru minimal harus 6 karakter".to_string()));
    }

    let user_row = sqlx::query("SELECT username, password_hash, is_active FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await?;

    let row = match user_row {
        Some(r) => r,
        None => {
            return Err(AppError::Auth(
                "Akun pengguna tidak ditemukan. Silakan login kembali.".to_string(),
            ))
        }
    };

    let is_active: bool = row.get("is_active");
    if !is_active {
        return Err(AppError::Auth(
            "Akun Anda telah dinonaktifkan. Hubungi administrator.".to_string(),
        ));
    }

    let username: String = row.get("username");
    let current_hash: String = row.get("password_hash");

    let parsed_hash = PasswordHash::new(&current_hash)
        .map_err(|e| AppError::Auth(format!("Hash error: {}", e)))?;

    Argon2::default()
        .verify_password(req.current_password.as_bytes(), &parsed_hash)
        .map_err(|_| AppError::Auth("Password saat ini salah".to_string()))?;

    let salt = SaltString::generate(&mut OsRng);
    let new_hash = Argon2::default()
        .hash_password(req.new_password.as_bytes(), &salt)
        .map_err(|e| AppError::Crypto(format!("Failed to hash password: {}", e)))?
        .to_string();

    sqlx::query(
        r#"
        UPDATE users
        SET password_hash = $1, must_change_password = FALSE, updated_at = NOW()
        WHERE id = $2
        "#,
    )
    .bind(new_hash)
    .bind(user_id)
    .execute(pool)
    .await?;

    // Audit log
    let _ = sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id)
        VALUES ($1, $2, 'CHANGE_PASSWORD', 'users', $3)
        "#,
    )
    .bind(user_id)
    .bind(&username)
    .bind(user_id.to_string())
    .execute(pool)
    .await;

    Ok(())
}
