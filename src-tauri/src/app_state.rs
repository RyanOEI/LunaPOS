use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use parking_lot::Mutex;
use tokio::sync::RwLock;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::auth::{AuthSession, DatabaseProfile};

#[derive(Clone)]
pub struct AppState {
    pub pool: Arc<RwLock<Option<PgPool>>>,
    pub active_profile: Arc<RwLock<Option<DatabaseProfile>>>,
    pub current_session: Arc<RwLock<Option<AuthSession>>>,
    pub config_dir: PathBuf,
    pub serial_scanner_stop: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}

impl AppState {
    pub fn new(config_dir: PathBuf) -> Self {
        Self {
            pool: Arc::new(RwLock::new(None)),
            active_profile: Arc::new(RwLock::new(None)),
            current_session: Arc::new(RwLock::new(None)),
            config_dir,
            serial_scanner_stop: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn get_pool(&self) -> Result<PgPool, AppError> {
        let guard = self.pool.read().await;
        match guard.as_ref() {
            Some(pool) => Ok(pool.clone()),
            None => Err(AppError::Database("Database is not connected. Please connect via Database Selector.".to_string())),
        }
    }

    pub async fn set_pool(&self, pool: Option<PgPool>) {
        let mut guard = self.pool.write().await;
        *guard = pool;
    }

    pub async fn get_active_profile(&self) -> Option<DatabaseProfile> {
        let guard = self.active_profile.read().await;
        guard.clone()
    }

    pub async fn set_active_profile(&self, profile: Option<DatabaseProfile>) {
        let mut guard = self.active_profile.write().await;
        *guard = profile;
    }

    pub async fn get_session(&self) -> Option<AuthSession> {
        let guard = self.current_session.read().await;
        guard.clone()
    }

    pub async fn set_session(&self, session: Option<AuthSession>) {
        let mut guard = self.current_session.write().await;
        *guard = session;
    }

    pub async fn revalidate_session(&self) -> Result<AuthSession, AppError> {
        let session = {
            let guard = self.current_session.read().await;
            guard
                .clone()
                .ok_or_else(|| AppError::Auth("No active session. Please log in.".to_string()))?
        };

        let pool_opt = {
            let guard = self.pool.read().await;
            guard.clone()
        };

        let Some(pool) = pool_opt else {
            return Ok(session);
        };

        let user_row = sqlx::query(
            r#"
            SELECT u.username, u.full_name, u.role_id, u.is_active, u.must_change_password,
                   r.name AS role_name
            FROM users u
            JOIN roles r ON r.id = u.role_id
            WHERE u.id = $1
            "#,
        )
        .bind(session.user_id)
        .fetch_optional(&pool)
        .await?;

        let Some(row) = user_row else {
            self.set_session(None).await;
            return Err(AppError::Auth(
                "Akun pengguna tidak ditemukan. Silakan login kembali.".to_string(),
            ));
        };

        let is_active: bool = row.get("is_active");
        if !is_active {
            self.set_session(None).await;
            return Err(AppError::Auth(
                "Akun Anda telah dinonaktifkan. Hubungi administrator.".to_string(),
            ));
        }

        let role_id: Uuid = row.get("role_id");
        let role_name: String = row.get("role_name");
        let username: String = row.get("username");
        let full_name: String = row.get("full_name");
        let must_change_password: bool = row.get("must_change_password");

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
        .fetch_all(&pool)
        .await?;

        let refreshed = AuthSession {
            user_id: session.user_id,
            username,
            full_name,
            role_id,
            role_name,
            permissions,
            must_change_password,
        };

        if refreshed.username != session.username
            || refreshed.full_name != session.full_name
            || refreshed.role_id != session.role_id
            || refreshed.role_name != session.role_name
            || refreshed.permissions != session.permissions
            || refreshed.must_change_password != session.must_change_password
        {
            self.set_session(Some(refreshed.clone())).await;
        }

        Ok(refreshed)
    }

    pub async fn refresh_session_if_present(&self) -> Option<AuthSession> {
        self.revalidate_session().await.ok()
    }

    pub async fn require_permission(&self, code: &str) -> Result<AuthSession, AppError> {
        let session = self.revalidate_session().await?;

        // Super Admin has all permissions
        if session.role_name == "Super Admin" {
            return Ok(session);
        }

        if session
            .permissions
            .iter()
            .any(|p| p.eq_ignore_ascii_case(code))
        {
            Ok(session)
        } else {
            Err(AppError::PermissionDenied(format!(
                "User '{}' does not have required permission '{}'",
                session.username, code
            )))
        }
    }

    pub async fn require_any_permission(&self, codes: &[&str]) -> Result<AuthSession, AppError> {
        let session = self.revalidate_session().await?;

        if session.role_name == "Super Admin" {
            return Ok(session);
        }

        if codes.iter().any(|code| {
            session
                .permissions
                .iter()
                .any(|p| p.eq_ignore_ascii_case(code))
        }) {
            Ok(session)
        } else {
            Err(AppError::PermissionDenied(format!(
                "User '{}' does not have any of required permissions [{}]",
                session.username,
                codes.join(", ")
            )))
        }
    }
}
