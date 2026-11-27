use std::collections::{HashMap, HashSet};

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHasher, SaltString},
    Argon2,
};
use chrono::{DateTime, Utc};
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::auth::{
    PermissionRecord, RoleCreateInput, RoleUpdateInput, RoleWithPermissions, UserCreateInput,
    UserListItem, UserResetPasswordInput, UserUpdateInput,
};

fn hash_argon2_password(password: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AppError::Crypto(format!("Failed to hash password: {}", e)))
        .map(|h| h.to_string())
}

fn normalize_opt(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn dedup_uuids(ids: &[Uuid]) -> Vec<Uuid> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(ids.len());
    for &id in ids {
        if seen.insert(id) {
            out.push(id);
        }
    }
    out
}

async fn validate_permission_ids_tx(
    tx: &mut Transaction<'_, Postgres>,
    permission_ids: &[Uuid],
) -> Result<Vec<String>, AppError> {
    if permission_ids.is_empty() {
        return Ok(Vec::new());
    }

    let rows = sqlx::query(
        r#"
        SELECT id, code
        FROM permissions
        WHERE id = ANY($1)
        ORDER BY module ASC, code ASC
        "#,
    )
    .bind(permission_ids)
    .fetch_all(&mut **tx)
    .await?;

    if rows.len() != permission_ids.len() {
        let found: HashSet<Uuid> = rows.iter().map(|r| r.get::<Uuid, _>("id")).collect();
        let missing: Vec<String> = permission_ids
            .iter()
            .filter(|id| !found.contains(id))
            .map(Uuid::to_string)
            .collect();
        return Err(AppError::Validation(format!(
            "Permission ID tidak ditemukan: {}",
            missing.join(", ")
        )));
    }

    Ok(rows.into_iter().map(|r| r.get::<String, _>("code")).collect())
}

async fn fetch_role_with_permissions_tx(
    tx: &mut Transaction<'_, Postgres>,
    role_id: Uuid,
) -> Result<RoleWithPermissions, AppError> {
    let role_row = sqlx::query(
        r#"
        SELECT r.id, r.name, r.description, r.is_system, r.created_at, r.updated_at,
               COUNT(u.id)::BIGINT AS user_count
        FROM roles r
        LEFT JOIN users u ON u.role_id = r.id
        WHERE r.id = $1
        GROUP BY r.id
        "#,
    )
    .bind(role_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Role tidak ditemukan".to_string()))?;

    let perm_rows = sqlx::query(
        r#"
        SELECT p.id, p.code
        FROM role_permissions rp
        JOIN permissions p ON p.id = rp.permission_id
        WHERE rp.role_id = $1
        ORDER BY p.module ASC, p.code ASC
        "#,
    )
    .bind(role_id)
    .fetch_all(&mut **tx)
    .await?;

    let permission_ids = perm_rows.iter().map(|r| r.get::<Uuid, _>("id")).collect();
    let permission_codes = perm_rows.iter().map(|r| r.get::<String, _>("code")).collect();

    Ok(RoleWithPermissions {
        id: role_row.get("id"),
        name: role_row.get("name"),
        description: role_row.get("description"),
        is_system: role_row.get("is_system"),
        permission_ids,
        permission_codes,
        user_count: role_row.get("user_count"),
        created_at: role_row.get("created_at"),
        updated_at: role_row.get("updated_at"),
    })
}

async fn fetch_user_list_item_tx(
    tx: &mut Transaction<'_, Postgres>,
    user_id: Uuid,
) -> Result<UserListItem, AppError> {
    sqlx::query_as::<_, UserListItem>(
        r#"
        SELECT u.id, u.username, u.full_name, u.phone, u.email,
               u.role_id, r.name AS role_name, r.is_system AS role_is_system,
               u.is_active, u.must_change_password, u.last_login_at,
               u.created_at, u.updated_at
        FROM users u
        JOIN roles r ON r.id = u.role_id
        WHERE u.id = $1
        "#,
    )
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("User tidak ditemukan".to_string()))
}

// ============================================================================
// Permissions & Roles CRUD
// ============================================================================

pub async fn permission_list(pool: &PgPool) -> Result<Vec<PermissionRecord>, AppError> {
    let rows = sqlx::query_as::<_, PermissionRecord>(
        r#"
        SELECT id, code, module, description, created_at
        FROM permissions
        ORDER BY module ASC, code ASC
        "#,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn role_list(pool: &PgPool) -> Result<Vec<RoleWithPermissions>, AppError> {
    let role_rows = sqlx::query(
        r#"
        SELECT r.id, r.name, r.description, r.is_system, r.created_at, r.updated_at,
               COUNT(u.id)::BIGINT AS user_count
        FROM roles r
        LEFT JOIN users u ON u.role_id = r.id
        GROUP BY r.id
        ORDER BY r.is_system DESC, r.name ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    let perm_rows = sqlx::query(
        r#"
        SELECT rp.role_id, p.id AS permission_id, p.code
        FROM role_permissions rp
        JOIN permissions p ON p.id = rp.permission_id
        ORDER BY p.module ASC, p.code ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    let mut perm_map: HashMap<Uuid, (Vec<Uuid>, Vec<String>)> = HashMap::new();
    for r in perm_rows {
        let role_id: Uuid = r.get("role_id");
        let perm_id: Uuid = r.get("permission_id");
        let code: String = r.get("code");
        let entry = perm_map.entry(role_id).or_insert_with(|| (Vec::new(), Vec::new()));
        entry.0.push(perm_id);
        entry.1.push(code);
    }

    let roles = role_rows
        .into_iter()
        .map(|r| {
            let id: Uuid = r.get("id");
            let (permission_ids, permission_codes) = perm_map.remove(&id).unwrap_or_default();
            RoleWithPermissions {
                id,
                name: r.get("name"),
                description: r.get("description"),
                is_system: r.get("is_system"),
                permission_ids,
                permission_codes,
                user_count: r.get("user_count"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            }
        })
        .collect();

    Ok(roles)
}

pub async fn role_create(
    pool: &PgPool,
    actor_user_id: Uuid,
    actor_username: &str,
    input: RoleCreateInput,
) -> Result<RoleWithPermissions, AppError> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Validation("Nama role wajib diisi".to_string()));
    }
    if name.chars().count() > 100 {
        return Err(AppError::Validation(
            "Nama role maksimal 100 karakter".to_string(),
        ));
    }
    let description = normalize_opt(input.description);
    let perm_ids = dedup_uuids(&input.permission_ids);

    let mut tx = pool.begin().await?;

    let dup_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM roles WHERE LOWER(name) = LOWER($1))")
            .bind(&name)
            .fetch_one(&mut *tx)
            .await?;
    if dup_exists {
        return Err(AppError::Validation(format!(
            "Role dengan nama '{}' sudah ada",
            name
        )));
    }

    let perm_codes = validate_permission_ids_tx(&mut tx, &perm_ids).await?;

    let role_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO roles (name, description, is_system)
        VALUES ($1, $2, FALSE)
        RETURNING id
        "#,
    )
    .bind(&name)
    .bind(&description)
    .fetch_one(&mut *tx)
    .await?;

    for perm_id in &perm_ids {
        sqlx::query("INSERT INTO role_permissions (role_id, permission_id) VALUES ($1, $2)")
            .bind(role_id)
            .bind(perm_id)
            .execute(&mut *tx)
            .await?;
    }

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, new_values)
        VALUES ($1, $2, 'CREATE', 'roles', $3, $4)
        "#,
    )
    .bind(actor_user_id)
    .bind(actor_username)
    .bind(role_id.to_string())
    .bind(serde_json::json!({
        "name": name,
        "description": description,
        "is_system": false,
        "permissions": perm_codes,
    }))
    .execute(&mut *tx)
    .await?;

    let result = fetch_role_with_permissions_tx(&mut tx, role_id).await?;
    tx.commit().await?;
    Ok(result)
}

pub async fn role_update(
    pool: &PgPool,
    actor_user_id: Uuid,
    actor_username: &str,
    role_id: Uuid,
    input: RoleUpdateInput,
) -> Result<RoleWithPermissions, AppError> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Validation("Nama role wajib diisi".to_string()));
    }
    if name.chars().count() > 100 {
        return Err(AppError::Validation(
            "Nama role maksimal 100 karakter".to_string(),
        ));
    }
    let description = normalize_opt(input.description);
    let perm_ids = dedup_uuids(&input.permission_ids);

    let mut tx = pool.begin().await?;

    let existing_row = sqlx::query(
        "SELECT id, name, description, is_system FROM roles WHERE id = $1 FOR UPDATE",
    )
    .bind(role_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Role tidak ditemukan".to_string()))?;

    let old_name: String = existing_row.get("name");
    let old_desc: Option<String> = existing_row.get("description");
    let is_system: bool = existing_row.get("is_system");

    let old_perm_rows = sqlx::query(
        r#"
        SELECT p.id, p.code
        FROM role_permissions rp
        JOIN permissions p ON p.id = rp.permission_id
        WHERE rp.role_id = $1
        ORDER BY p.module ASC, p.code ASC
        "#,
    )
    .bind(role_id)
    .fetch_all(&mut *tx)
    .await?;

    let old_perm_ids: HashSet<Uuid> = old_perm_rows.iter().map(|r| r.get::<Uuid, _>("id")).collect();
    let old_perm_codes: Vec<String> = old_perm_rows
        .iter()
        .map(|r| r.get::<String, _>("code"))
        .collect();

    if is_system {
        if name != old_name {
            return Err(AppError::Validation(format!(
                "Nama role sistem '{}' tidak dapat diubah",
                old_name
            )));
        }
        let requested_set: HashSet<Uuid> = perm_ids.iter().copied().collect();
        if requested_set != old_perm_ids {
            return Err(AppError::Validation(format!(
                "Izin pada role sistem '{}' dilindungi dan tidak dapat dikurangi atau diubah",
                old_name
            )));
        }
    } else {
        let dup_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM roles WHERE LOWER(name) = LOWER($1) AND id <> $2)",
        )
        .bind(&name)
        .bind(role_id)
        .fetch_one(&mut *tx)
        .await?;
        if dup_exists {
            return Err(AppError::Validation(format!(
                "Role dengan nama '{}' sudah digunakan",
                name
            )));
        }
    }

    let new_perm_codes = validate_permission_ids_tx(&mut tx, &perm_ids).await?;

    sqlx::query(
        "UPDATE roles SET name = $1, description = $2, updated_at = NOW() WHERE id = $3",
    )
    .bind(&name)
    .bind(&description)
    .bind(role_id)
    .execute(&mut *tx)
    .await?;

    if !is_system {
        sqlx::query("DELETE FROM role_permissions WHERE role_id = $1")
            .bind(role_id)
            .execute(&mut *tx)
            .await?;

        for perm_id in &perm_ids {
            sqlx::query(
                "INSERT INTO role_permissions (role_id, permission_id) VALUES ($1, $2)",
            )
            .bind(role_id)
            .bind(perm_id)
            .execute(&mut *tx)
            .await?;
        }
    }

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, old_values, new_values)
        VALUES ($1, $2, 'UPDATE', 'roles', $3, $4, $5)
        "#,
    )
    .bind(actor_user_id)
    .bind(actor_username)
    .bind(role_id.to_string())
    .bind(serde_json::json!({
        "name": old_name,
        "description": old_desc,
        "is_system": is_system,
        "permissions": old_perm_codes,
    }))
    .bind(serde_json::json!({
        "name": name,
        "description": description,
        "is_system": is_system,
        "permissions": new_perm_codes,
    }))
    .execute(&mut *tx)
    .await?;

    let result = fetch_role_with_permissions_tx(&mut tx, role_id).await?;
    tx.commit().await?;
    Ok(result)
}

pub async fn role_delete(
    pool: &PgPool,
    actor_user_id: Uuid,
    actor_username: &str,
    role_id: Uuid,
) -> Result<(), AppError> {
    let mut tx = pool.begin().await?;

    let role_row = sqlx::query("SELECT id, name, description, is_system FROM roles WHERE id = $1 FOR UPDATE")
        .bind(role_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Role tidak ditemukan".to_string()))?;

    let name: String = role_row.get("name");
    let description: Option<String> = role_row.get("description");
    let is_system: bool = role_row.get("is_system");

    if is_system {
        return Err(AppError::Validation(format!(
            "Role sistem '{}' dilindungi dan tidak dapat dihapus",
            name
        )));
    }

    let user_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE role_id = $1")
        .bind(role_id)
        .fetch_one(&mut *tx)
        .await?;

    if user_count > 0 {
        return Err(AppError::Validation(format!(
            "Role '{}' tidak dapat dihapus karena masih digunakan oleh {} pengguna",
            name, user_count
        )));
    }

    sqlx::query("DELETE FROM roles WHERE id = $1")
        .bind(role_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, old_values)
        VALUES ($1, $2, 'DELETE', 'roles', $3, $4)
        "#,
    )
    .bind(actor_user_id)
    .bind(actor_username)
    .bind(role_id.to_string())
    .bind(serde_json::json!({
        "name": name,
        "description": description,
        "is_system": false,
    }))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

// ============================================================================
// User Management CRUD
// ============================================================================

pub async fn user_list(pool: &PgPool) -> Result<Vec<UserListItem>, AppError> {
    let rows = sqlx::query_as::<_, UserListItem>(
        r#"
        SELECT u.id, u.username, u.full_name, u.phone, u.email,
               u.role_id, r.name AS role_name, r.is_system AS role_is_system,
               u.is_active, u.must_change_password, u.last_login_at,
               u.created_at, u.updated_at
        FROM users u
        JOIN roles r ON r.id = u.role_id
        ORDER BY r.is_system DESC, u.created_at ASC, u.username ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn user_create(
    pool: &PgPool,
    actor_user_id: Uuid,
    actor_username: &str,
    input: UserCreateInput,
) -> Result<UserListItem, AppError> {
    let username = input.username.trim().to_string();
    if username.len() < 3 || username.len() > 64 {
        return Err(AppError::Validation(
            "Username harus 3 hingga 64 karakter".to_string(),
        ));
    }
    if !username
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
    {
        return Err(AppError::Validation(
            "Username hanya boleh berisi huruf, angka, titik (.), garis bawah (_), atau tanda hubung (-)"
                .to_string(),
        ));
    }

    let full_name = input.full_name.trim().to_string();
    if full_name.is_empty() {
        return Err(AppError::Validation("Nama lengkap wajib diisi".to_string()));
    }
    if full_name.chars().count() > 150 {
        return Err(AppError::Validation(
            "Nama lengkap maksimal 150 karakter".to_string(),
        ));
    }

    if input.password.len() < 6 {
        return Err(AppError::Validation(
            "Password awal minimal 6 karakter".to_string(),
        ));
    }

    let phone = normalize_opt(input.phone);
    if let Some(ref p) = phone {
        if p.chars().count() > 50 {
            return Err(AppError::Validation(
                "Nomor telepon maksimal 50 karakter".to_string(),
            ));
        }
    }

    let email = normalize_opt(input.email);
    if let Some(ref em) = email {
        if em.chars().count() > 150 || !em.contains('@') {
            return Err(AppError::Validation(
                "Format email tidak valid (maksimal 150 karakter)".to_string(),
            ));
        }
    }

    let is_active = input.is_active.unwrap_or(true);
    let must_change_password = input.must_change_password.unwrap_or(true);

    let mut tx = pool.begin().await?;

    let role_name: Option<String> = sqlx::query_scalar("SELECT name FROM roles WHERE id = $1")
        .bind(input.role_id)
        .fetch_optional(&mut *tx)
        .await?;
    let role_name = role_name.ok_or_else(|| AppError::NotFound("Role tidak ditemukan".to_string()))?;

    let dup_user: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE LOWER(username) = LOWER($1))")
            .bind(&username)
            .fetch_one(&mut *tx)
            .await?;
    if dup_user {
        return Err(AppError::Validation(format!(
            "Username '{}' sudah terdaftar",
            username
        )));
    }

    if let Some(ref em) = email {
        let dup_email: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM users WHERE email IS NOT NULL AND LOWER(email) = LOWER($1))",
        )
        .bind(em)
        .fetch_one(&mut *tx)
        .await?;
        if dup_email {
            return Err(AppError::Validation(format!(
                "Email '{}' sudah digunakan oleh pengguna lain",
                em
            )));
        }
    }

    let password_hash = hash_argon2_password(&input.password)?;

    let new_user_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO users (username, full_name, phone, email, password_hash, role_id, is_active, must_change_password)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING id
        "#,
    )
    .bind(&username)
    .bind(&full_name)
    .bind(&phone)
    .bind(&email)
    .bind(&password_hash)
    .bind(input.role_id)
    .bind(is_active)
    .bind(must_change_password)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, new_values)
        VALUES ($1, $2, 'CREATE', 'users', $3, $4)
        "#,
    )
    .bind(actor_user_id)
    .bind(actor_username)
    .bind(new_user_id.to_string())
    .bind(serde_json::json!({
        "username": username,
        "full_name": full_name,
        "phone": phone,
        "email": email,
        "role_id": input.role_id,
        "role_name": role_name,
        "is_active": is_active,
        "must_change_password": must_change_password,
    }))
    .execute(&mut *tx)
    .await?;

    let created = fetch_user_list_item_tx(&mut tx, new_user_id).await?;
    tx.commit().await?;
    Ok(created)
}

pub async fn user_update(
    pool: &PgPool,
    actor_user_id: Uuid,
    actor_username: &str,
    user_id: Uuid,
    input: UserUpdateInput,
) -> Result<UserListItem, AppError> {
    let full_name = input.full_name.trim().to_string();
    if full_name.is_empty() {
        return Err(AppError::Validation("Nama lengkap wajib diisi".to_string()));
    }
    if full_name.chars().count() > 150 {
        return Err(AppError::Validation(
            "Nama lengkap maksimal 150 karakter".to_string(),
        ));
    }

    let phone = normalize_opt(input.phone);
    if let Some(ref p) = phone {
        if p.chars().count() > 50 {
            return Err(AppError::Validation(
                "Nomor telepon maksimal 50 karakter".to_string(),
            ));
        }
    }

    let email = normalize_opt(input.email);
    if let Some(ref em) = email {
        if em.chars().count() > 150 || !em.contains('@') {
            return Err(AppError::Validation(
                "Format email tidak valid (maksimal 150 karakter)".to_string(),
            ));
        }
    }

    if user_id == actor_user_id && !input.is_active {
        return Err(AppError::Validation(
            "Anda tidak dapat menonaktifkan akun Anda sendiri yang sedang aktif".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;

    // Lock active system Super Admin rows in deterministic ID order BEFORE locking the target row
    // so concurrent dual-Super-Admin mutual deactivation/demotion serializes without deadlocks
    // or TOCTOU races under PostgreSQL READ COMMITTED.
    let active_super_admin_ids: Vec<Uuid> = sqlx::query_scalar(
        r#"
        SELECT u.id
        FROM users u
        JOIN roles r ON r.id = u.role_id
        WHERE r.is_system = TRUE AND u.is_active = TRUE
        ORDER BY u.id ASC
        FOR UPDATE OF u
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;

    let existing_row = sqlx::query(
        r#"
        SELECT u.id, u.username, u.full_name, u.phone, u.email, u.role_id, u.is_active,
               r.name AS role_name, r.is_system AS role_is_system
        FROM users u
        JOIN roles r ON r.id = u.role_id
        WHERE u.id = $1
        FOR UPDATE OF u
        "#,
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("User tidak ditemukan".to_string()))?;

    let target_username: String = existing_row.get("username");
    let old_full_name: String = existing_row.get("full_name");
    let old_phone: Option<String> = existing_row.get("phone");
    let old_email: Option<String> = existing_row.get("email");
    let old_role_id: Uuid = existing_row.get("role_id");
    let old_role_name: String = existing_row.get("role_name");
    let old_role_is_system: bool = existing_row.get("role_is_system");
    let old_is_active: bool = existing_row.get("is_active");

    let new_role_row = sqlx::query("SELECT name, is_system FROM roles WHERE id = $1")
        .bind(input.role_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Role tujuan tidak ditemukan".to_string()))?;
    let new_role_name: String = new_role_row.get("name");
    let new_role_is_system: bool = new_role_row.get("is_system");

    // Guard against removing or deactivating the last active Super Admin
    if old_role_is_system && old_is_active && (!input.is_active || !new_role_is_system) {
        let other_active_super_admins = active_super_admin_ids
            .iter()
            .filter(|&&id| id != user_id)
            .count();

        if other_active_super_admins == 0 {
            return Err(AppError::Validation(
                "Tidak dapat menonaktifkan atau menurunkan role Super Admin aktif terakhir".to_string(),
            ));
        }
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
                "Email '{}' sudah digunakan oleh pengguna lain",
                em
            )));
        }
    }

    sqlx::query(
        r#"
        UPDATE users
        SET full_name = $1, phone = $2, email = $3, role_id = $4, is_active = $5, updated_at = NOW()
        WHERE id = $6
        "#,
    )
    .bind(&full_name)
    .bind(&phone)
    .bind(&email)
    .bind(input.role_id)
    .bind(input.is_active)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, old_values, new_values)
        VALUES ($1, $2, 'UPDATE', 'users', $3, $4, $5)
        "#,
    )
    .bind(actor_user_id)
    .bind(actor_username)
    .bind(user_id.to_string())
    .bind(serde_json::json!({
        "username": target_username,
        "full_name": old_full_name,
        "phone": old_phone,
        "email": old_email,
        "role_id": old_role_id,
        "role_name": old_role_name,
        "is_active": old_is_active,
    }))
    .bind(serde_json::json!({
        "username": target_username,
        "full_name": full_name,
        "phone": phone,
        "email": email,
        "role_id": input.role_id,
        "role_name": new_role_name,
        "is_active": input.is_active,
    }))
    .execute(&mut *tx)
    .await?;

    let updated = fetch_user_list_item_tx(&mut tx, user_id).await?;
    tx.commit().await?;
    Ok(updated)
}

pub async fn user_reset_password(
    pool: &PgPool,
    actor_user_id: Uuid,
    actor_username: &str,
    user_id: Uuid,
    input: UserResetPasswordInput,
) -> Result<UserListItem, AppError> {
    if input.new_password.len() < 6 {
        return Err(AppError::Validation(
            "Password baru minimal harus 6 karakter".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;

    let target_username: String =
        sqlx::query_scalar("SELECT username FROM users WHERE id = $1 FOR UPDATE")
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound("User tidak ditemukan".to_string()))?;

    let new_hash = hash_argon2_password(&input.new_password)?;
    let now: DateTime<Utc> = Utc::now();

    sqlx::query(
        r#"
        UPDATE users
        SET password_hash = $1, must_change_password = TRUE, updated_at = NOW()
        WHERE id = $2
        "#,
    )
    .bind(&new_hash)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, metadata)
        VALUES ($1, $2, 'RESET_PASSWORD', 'users', $3, $4)
        "#,
    )
    .bind(actor_user_id)
    .bind(actor_username)
    .bind(user_id.to_string())
    .bind(serde_json::json!({
        "target_username": target_username,
        "must_change_password": true,
        "reset_at": now.to_rfc3339(),
    }))
    .execute(&mut *tx)
    .await?;

    let updated = fetch_user_list_item_tx(&mut tx, user_id).await?;
    tx.commit().await?;
    Ok(updated)
}
