use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use chrono::{DateTime, Utc};
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::auth::{
    AuthSession, ChangePasswordRequest, LoginRequest, UpdateOwnProfileRequest, UserProfile,
};
use crate::services::rbac_service::{validate_user_profile_fields, validate_username};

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

/// Fetches the currently logged-in user's profile details.
pub async fn get_own_profile(pool: &PgPool, user_id: Uuid) -> Result<UserProfile, AppError> {
    let row = sqlx::query(
        r#"
        SELECT u.id, u.username, u.full_name, u.phone, u.email, u.is_active,
               u.last_login_at, r.name AS role_name
        FROM users u
        JOIN roles r ON r.id = u.role_id
        WHERE u.id = $1
        "#,
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| {
        AppError::Auth("Akun pengguna tidak ditemukan. Silakan login kembali.".to_string())
    })?;

    let is_active: bool = row.get("is_active");
    if !is_active {
        return Err(AppError::Auth(
            "Akun Anda telah dinonaktifkan. Hubungi administrator.".to_string(),
        ));
    }

    Ok(UserProfile {
        user_id: row.get("id"),
        username: row.get("username"),
        full_name: row.get("full_name"),
        phone: row.get("phone"),
        email: row.get("email"),
        role_name: row.get("role_name"),
        last_login_at: row.get("last_login_at"),
    })
}

/// Updates the logged-in user's own profile (username, full_name, phone, email).
/// Requires current password verification if `username` is being changed.
pub async fn update_own_profile(
    pool: &PgPool,
    user_id: Uuid,
    req: UpdateOwnProfileRequest,
) -> Result<UserProfile, AppError> {
    let username = validate_username(&req.username)?;
    let (full_name, phone, email) =
        validate_user_profile_fields(&req.full_name, req.phone, req.email)?;

    let mut tx = pool.begin().await?;

    let existing_row = sqlx::query(
        r#"
        SELECT u.username, u.full_name, u.phone, u.email, u.password_hash, u.is_active,
               u.last_login_at, r.name AS role_name
        FROM users u
        JOIN roles r ON r.id = u.role_id
        WHERE u.id = $1
        FOR UPDATE OF u
        "#,
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        AppError::Auth("Akun pengguna tidak ditemukan. Silakan login kembali.".to_string())
    })?;

    let is_active: bool = existing_row.get("is_active");
    if !is_active {
        return Err(AppError::Auth(
            "Akun Anda telah dinonaktifkan. Hubungi administrator.".to_string(),
        ));
    }

    let old_username: String = existing_row.get("username");
    let old_full_name: String = existing_row.get("full_name");
    let old_phone: Option<String> = existing_row.get("phone");
    let old_email: Option<String> = existing_row.get("email");
    let password_hash: String = existing_row.get("password_hash");
    let role_name: String = existing_row.get("role_name");
    let last_login_at: Option<DateTime<Utc>> = existing_row.get("last_login_at");

    if username != old_username {
        let supplied = req
            .current_password
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AppError::Auth(
                    "Password saat ini wajib diisi untuk mengubah username".to_string(),
                )
            })?;

        let parsed_hash = PasswordHash::new(&password_hash)
            .map_err(|e| AppError::Auth(format!("Hash error: {}", e)))?;
        Argon2::default()
            .verify_password(supplied.as_bytes(), &parsed_hash)
            .map_err(|_| AppError::Auth("Password saat ini salah".to_string()))?;
    }

    let dup_user: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users WHERE LOWER(username) = LOWER($1) AND id <> $2)",
    )
    .bind(&username)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    if dup_user {
        return Err(AppError::Validation(format!(
            "Username '{}' sudah digunakan pengguna lain",
            username
        )));
    }

    if let Some(ref em) = email {
        let dup_email: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM users WHERE email IS NOT NULL AND LOWER(email) = LOWER($1) AND id <> $2)",
        )
        .bind(em)
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
        if dup_email {
            return Err(AppError::Validation(format!(
                "Email '{}' sudah digunakan pengguna lain",
                em
            )));
        }
    }

    sqlx::query(
        r#"
        UPDATE users
        SET username = $1, full_name = $2, phone = $3, email = $4, updated_at = NOW()
        WHERE id = $5
        "#,
    )
    .bind(&username)
    .bind(&full_name)
    .bind(&phone)
    .bind(&email)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, old_values, new_values)
        VALUES ($1, $2, 'UPDATE_PROFILE', 'users', $3, $4, $5)
        "#,
    )
    .bind(user_id)
    .bind(&username)
    .bind(user_id.to_string())
    .bind(serde_json::json!({
        "username": old_username,
        "full_name": old_full_name,
        "phone": old_phone,
        "email": old_email,
    }))
    .bind(serde_json::json!({
        "username": username,
        "full_name": full_name,
        "phone": phone,
        "email": email,
    }))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(UserProfile {
        user_id,
        username,
        full_name,
        phone,
        email,
        role_name,
        last_login_at,
    })
}
