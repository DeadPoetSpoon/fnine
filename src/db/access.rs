use crate::db::members::{Member, MemberRole};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Audience {
    Family,
    #[default]
    Adults,
    Private,
}

impl Audience {
    pub fn allows(self, member: &Member, owner_id: &str) -> bool {
        if member.id == owner_id {
            return true;
        }
        match self {
            Self::Family => true,
            Self::Adults => matches!(member.role, MemberRole::Owner | MemberRole::Adult),
            Self::Private => member.id == owner_id,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessPolicy {
    #[serde(default = "default_owner")]
    pub owner_id: String,
    #[serde(default)]
    pub audience: Audience,
}

impl Default for AccessPolicy {
    fn default() -> Self {
        Self {
            owner_id: default_owner(),
            audience: Audience::Adults,
        }
    }
}

fn default_owner() -> String {
    "owner".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AccessData {
    #[serde(default)]
    pub books: HashMap<String, AccessPolicy>,
    #[serde(default)]
    pub annotations: HashMap<String, AccessPolicy>,
    #[serde(default)]
    pub bookmarks: HashMap<String, AccessPolicy>,
}
