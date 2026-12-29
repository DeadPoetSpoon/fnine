use crate::{db::settings::Settings, error::AppError};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub fn valid_pin(pin: &str) -> bool {
    (4..=32).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MemberRole {
    Owner,
    #[default]
    Adult,
    Child,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Member {
    pub id: String,
    pub display_name: String,
    pub role: MemberRole,
    #[serde(default)]
    pub pin_hash: Option<String>,
    #[serde(default)]
    pub preferences: Option<Settings>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub finished: std::collections::BTreeSet<String>,
    pub created_at: DateTime<Utc>,
}

impl Member {
    pub fn owner() -> Self {
        Self {
            id: "owner".into(),
            display_name: String::new(),
            preferences: None,
            finished: Default::default(),
            role: MemberRole::Owner,
            pin_hash: None,
            created_at: Utc::now(),
        }
    }

    pub fn requires_pin(&self) -> bool {
        self.pin_hash.is_some()
    }

    pub fn is_owner(&self) -> bool {
        self.role == MemberRole::Owner
    }

    pub fn can_upload(&self) -> bool {
        self.role != MemberRole::Child
    }

    pub fn role_label(&self) -> &'static str {
        match self.role {
            MemberRole::Owner => "member.owner",
            MemberRole::Adult => "member.adult",
            MemberRole::Child => "member.child",
        }
    }

    pub async fn set_pin(&mut self, pin: String) -> Result<(), AppError> {
        let salt = SaltString::encode_b64(uuid::Uuid::new_v4().as_bytes())
            .map_err(|_| AppError::Internal("PIN salt generation failed".into()))?;
        self.pin_hash = Some(
            tokio::task::spawn_blocking(move || {
                Argon2::default()
                    .hash_password(pin.as_bytes(), &salt)
                    .map(|hash| hash.to_string())
                    .map_err(|_| AppError::Internal("PIN hashing failed".into()))
            })
            .await
            .map_err(|e| AppError::Internal(e.to_string()))??,
        );
        Ok(())
    }

    pub async fn verify_pin(&self, pin: &str) -> bool {
        let Some(value) = self.pin_hash.clone() else {
            return self.role == MemberRole::Child && pin.is_empty();
        };
        if value.starts_with("$argon2") {
            let pin = pin.to_string();
            return tokio::task::spawn_blocking(move || {
                PasswordHash::new(&value).is_ok_and(|hash| {
                    Argon2::default()
                        .verify_password(pin.as_bytes(), &hash)
                        .is_ok()
                })
            })
            .await
            .unwrap_or(false);
        }
        // Read v0.11 PINs until the next successful login.
        let Some((salt, expected)) = value.split_once('$') else {
            return false;
        };
        hash_pin(salt, pin) == expected
    }
}

fn hash_pin(salt: &str, pin: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(pin.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MembersData {
    pub members: Vec<Member>,
}

#[derive(Debug, Clone)]
pub struct CurrentMember {
    pub member: Member,
}
