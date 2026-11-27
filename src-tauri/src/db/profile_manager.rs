use std::fs;
use std::path::{Path, PathBuf};
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use rand::RngCore;
use uuid::Uuid;

use crate::error::AppError;
use crate::models::auth::DatabaseProfile;

const PROFILE_FILE_NAME: &str = "profiles.enc";
// Deterministic 32-byte key derived for AES-256-GCM local profile storage
const ENCRYPTION_KEY_BYTES: [u8; 32] = [
    0x4c, 0x75, 0x6e, 0x61, 0x50, 0x4f, 0x53, 0x5f, // LunaPOS_
    0x53, 0x65, 0x63, 0x75, 0x72, 0x65, 0x5f, 0x44, // Secure_D
    0x42, 0x5f, 0x50, 0x72, 0x6f, 0x66, 0x69, 0x6c, // B_Profil
    0x65, 0x73, 0x5f, 0x32, 0x30, 0x32, 0x36, 0x21, // es_2026!
];

fn get_profile_path(config_dir: &Path) -> PathBuf {
    config_dir.join(PROFILE_FILE_NAME)
}

fn encrypt_data(data: &[u8]) -> Result<Vec<u8>, AppError> {
    let cipher = Aes256Gcm::new_from_slice(&ENCRYPTION_KEY_BYTES)
        .map_err(|e| AppError::Crypto(format!("Failed to create cipher: {}", e)))?;

    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, data)
        .map_err(|e| AppError::Crypto(format!("Encryption error: {}", e)))?;

    let mut combined = Vec::with_capacity(12 + ciphertext.len());
    combined.extend_from_slice(&nonce_bytes);
    combined.extend_from_slice(&ciphertext);

    Ok(combined)
}

fn decrypt_data(encrypted: &[u8]) -> Result<Vec<u8>, AppError> {
    if encrypted.len() < 12 {
        return Err(AppError::Crypto("Encrypted profile payload too short".to_string()));
    }

    let cipher = Aes256Gcm::new_from_slice(&ENCRYPTION_KEY_BYTES)
        .map_err(|e| AppError::Crypto(format!("Failed to create cipher: {}", e)))?;

    let nonce_bytes = &encrypted[..12];
    let ciphertext = &encrypted[12..];
    let nonce = Nonce::from_slice(nonce_bytes);

    let plaintext = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|e| AppError::Crypto(format!("Decryption error: {}", e)))?;

    Ok(plaintext)
}

pub fn list_profiles(config_dir: &Path) -> Result<Vec<DatabaseProfile>, AppError> {
    let path = get_profile_path(config_dir);
    if !path.exists() {
        // If file doesn't exist, create it with a default local profile
        let default_profile = DatabaseProfile {
            id: Uuid::new_v4(),
            profile_name: "PostgreSQL Localhost".to_string(),
            host: "127.0.0.1".to_string(),
            port: 5432,
            username: "LunaPOS".to_string(),
            password: "051120".to_string(),
            database_name: "lunapos_db".to_string(),
        };
        let initial_profiles = vec![default_profile];
        save_all_profiles(config_dir, &initial_profiles)?;
        return Ok(initial_profiles);
    }

    let raw = fs::read(&path)?;
    if raw.is_empty() {
        return Ok(Vec::new());
    }

    let plaintext = decrypt_data(&raw)?;
    let profiles: Vec<DatabaseProfile> = serde_json::from_slice(&plaintext)?;
    Ok(profiles)
}

fn save_all_profiles(config_dir: &Path, profiles: &[DatabaseProfile]) -> Result<(), AppError> {
    if !config_dir.exists() {
        fs::create_dir_all(config_dir)?;
    }

    let json = serde_json::to_vec(profiles)?;
    let encrypted = encrypt_data(&json)?;
    let path = get_profile_path(config_dir);
    fs::write(&path, encrypted)?;
    Ok(())
}

pub fn get_profile(config_dir: &Path, id: Uuid) -> Result<Option<DatabaseProfile>, AppError> {
    let profiles = list_profiles(config_dir)?;
    Ok(profiles.into_iter().find(|p| p.id == id))
}

pub fn save_profile(config_dir: &Path, mut profile: DatabaseProfile) -> Result<DatabaseProfile, AppError> {
    profile.profile_name = profile.profile_name.trim().to_string();
    profile.host = profile.host.trim().to_string();
    profile.username = profile.username.trim().to_string();
    profile.database_name = profile.database_name.trim().to_string();

    if profile.profile_name.is_empty() {
        return Err(AppError::Validation("Profile name cannot be empty".to_string()));
    }
    if profile.host.is_empty() {
        return Err(AppError::Validation("Host cannot be empty".to_string()));
    }
    if profile.port == 0 {
        return Err(AppError::Validation("Port must be greater than 0".to_string()));
    }
    if profile.username.is_empty() {
        return Err(AppError::Validation("Username cannot be empty".to_string()));
    }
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

    let mut profiles = list_profiles(config_dir)?;
    if let Some(pos) = profiles.iter().position(|p| p.id == profile.id) {
        profiles[pos] = profile.clone();
    } else {
        profiles.push(profile.clone());
    }
    save_all_profiles(config_dir, &profiles)?;
    Ok(profile)
}

pub fn delete_profile(config_dir: &Path, id: Uuid) -> Result<(), AppError> {
    let mut profiles = list_profiles(config_dir)?;
    profiles.retain(|p| p.id != id);
    save_all_profiles(config_dir, &profiles)?;
    Ok(())
}

pub async fn test_connection(profile: &DatabaseProfile) -> Result<bool, AppError> {
    use std::time::Duration;
    use tokio::time::timeout;
    use sqlx::postgres::PgConnectOptions;
    use sqlx::ConnectOptions;

    let options = PgConnectOptions::new()
        .host(&profile.host)
        .port(profile.port)
        .username(&profile.username)
        .password(&profile.password)
        .database("postgres");

    let connect_future = options.connect();
    match timeout(Duration::from_secs(5), connect_future).await {
        Ok(Ok(conn)) => {
            use sqlx::Connection;
            let _ = conn.close().await;
            Ok(true)
        }
        Ok(Err(e)) => Err(AppError::Database(format!("Failed to connect to PostgreSQL server: {}", e))),
        Err(_) => Err(AppError::Database("Connection timed out after 5 seconds".to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_profile_encryption_roundtrip() {
        let temp_dir = std::env::temp_dir().join(format!("lunapos_test_{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).unwrap();

        let profile = DatabaseProfile {
            id: Uuid::new_v4(),
            profile_name: "Test Profile".to_string(),
            host: "127.0.0.1".to_string(),
            port: 5432,
            username: "LunaPOS".to_string(),
            password: "051120".to_string(),
            database_name: "test_db".to_string(),
        };

        save_profile(&temp_dir, profile.clone()).unwrap();

        let loaded = get_profile(&temp_dir, profile.id).unwrap();
        assert!(loaded.is_some());
        let loaded = loaded.unwrap();
        assert_eq!(loaded.profile_name, "Test Profile");
        assert_eq!(loaded.host, "127.0.0.1");
        assert_eq!(loaded.port, 5432);
        assert_eq!(loaded.password, "051120");

        delete_profile(&temp_dir, profile.id).unwrap();
        let after_delete = get_profile(&temp_dir, profile.id).unwrap();
        assert!(after_delete.is_none());

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_save_profile_validates_required_fields() {
        let temp_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("target/test_tmp_pm_{}", Uuid::new_v4()));
        fs::create_dir_all(&temp_dir).unwrap();

        let base = DatabaseProfile {
            id: Uuid::new_v4(),
            profile_name: "Valid".to_string(),
            host: "127.0.0.1".to_string(),
            port: 5432,
            username: "LunaPOS".to_string(),
            password: "pw".to_string(),
            database_name: "lunapos_db".to_string(),
        };

        let mut bad_name = base.clone();
        bad_name.profile_name = "   ".to_string();
        assert!(matches!(save_profile(&temp_dir, bad_name), Err(AppError::Validation(_))));

        let mut bad_host = base.clone();
        bad_host.host = "".to_string();
        assert!(matches!(save_profile(&temp_dir, bad_host), Err(AppError::Validation(_))));

        let mut bad_port = base.clone();
        bad_port.port = 0;
        assert!(matches!(save_profile(&temp_dir, bad_port), Err(AppError::Validation(_))));

        let mut bad_user = base.clone();
        bad_user.username = " ".to_string();
        assert!(matches!(save_profile(&temp_dir, bad_user), Err(AppError::Validation(_))));

        let mut bad_db_empty = base.clone();
        bad_db_empty.database_name = "".to_string();
        assert!(matches!(save_profile(&temp_dir, bad_db_empty), Err(AppError::Validation(_))));

        let mut bad_db_chars = base.clone();
        bad_db_chars.database_name = "bad-db;drop".to_string();
        assert!(matches!(save_profile(&temp_dir, bad_db_chars), Err(AppError::Validation(_))));

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
