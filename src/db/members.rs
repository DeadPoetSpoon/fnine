use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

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
    pub created_at: DateTime<Utc>,
}

impl Member {
    pub fn owner() -> Self {
        Self {
            id: "owner".into(),
            display_name: "Owner".into(),
            role: MemberRole::Owner,
            pin_hash: None,
            created_at: Utc::now(),
        }
    }

    pub fn requires_pin(&self) -> bool {
        self.pin_hash.is_some()
    }

    pub fn set_pin(&mut self, pin: &str) {
        let salt = uuid::Uuid::new_v4().simple().to_string();
        self.pin_hash = Some(format!("{salt}${}", hash_pin(&salt, pin)));
    }

    pub fn verify_pin(&self, pin: &str) -> bool {
        let Some(value) = &self.pin_hash else {
            return true;
        };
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
    pub authenticated: bool,
}
