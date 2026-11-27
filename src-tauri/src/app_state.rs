use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use parking_lot::Mutex;
use tokio::sync::RwLock;
use sqlx::PgPool;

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

    pub async fn require_permission(&self, code: &str) -> Result<AuthSession, AppError> {
        let guard = self.current_session.read().await;
        match guard.as_ref() {
            Some(session) => {
                // Super Admin has all permissions
                if session.role_name == "Super Admin" {
                    return Ok(session.clone());
                }

                if session.permissions.iter().any(|p| p.eq_ignore_ascii_case(code)) {
                    Ok(session.clone())
                } else {
                    Err(AppError::PermissionDenied(format!(
                        "User '{}' does not have required permission '{}'",
                        session.username, code
                    )))
                }
            }
            None => Err(AppError::Auth("No active session. Please log in.".to_string())),
        }
    }

    pub async fn require_any_permission(&self, codes: &[&str]) -> Result<AuthSession, AppError> {
        let guard = self.current_session.read().await;
        match guard.as_ref() {
            Some(session) => {
                if session.role_name == "Super Admin" {
                    return Ok(session.clone());
                }

                if codes.iter().any(|code| {
                    session
                        .permissions
                        .iter()
                        .any(|p| p.eq_ignore_ascii_case(code))
                }) {
                    Ok(session.clone())
                } else {
                    Err(AppError::PermissionDenied(format!(
                        "User '{}' does not have any of required permissions [{}]",
                        session.username,
                        codes.join(", ")
                    )))
                }
            }
            None => Err(AppError::Auth("No active session. Please log in.".to_string())),
        }
    }
}
