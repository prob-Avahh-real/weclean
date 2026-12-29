use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::category::CacheCategory;
use crate::config::DeleteMode;
use crate::error::Result;

const MAX_HISTORY: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub timestamp: String,
    pub dry_run: bool,
    pub delete_mode: DeleteMode,
    pub bytes_planned: u64,
    pub bytes_freed: u64,
    pub files_planned: u64,
    pub files_deleted: u64,
    pub skipped_protected: u64,
    pub skipped_retention: u64,
    pub skipped_whitelist: u64,
    pub errors: Vec<String>,
    pub categories: Vec<HistoryCategory>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryCategory {
    pub category: CacheCategory,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HistoryLog {
    pub entries: Vec<HistoryEntry>,
}

impl HistoryEntry {
    pub fn new(dry_run: bool, delete_mode: DeleteMode) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            timestamp: OffsetDateTime::now_utc()
                .format(&Rfc3339)
                .unwrap_or_else(|_| "unknown".into()),
            dry_run,
            delete_mode,
            bytes_planned: 0,
            bytes_freed: 0,
            files_planned: 0,
            files_deleted: 0,
            skipped_protected: 0,
            skipped_retention: 0,
            skipped_whitelist: 0,
            errors: Vec::new(),
            categories: Vec::new(),
        }
    }
}

pub fn load_history(path: &Path) -> Result<HistoryLog> {
    if !path.exists() {
        return Ok(HistoryLog::default());
    }
    let raw = fs::read_to_string(path)?;
    if raw.trim().is_empty() {
        return Ok(HistoryLog::default());
    }
    Ok(serde_json::from_str(&raw)?)
}

pub fn append_history(path: &Path, entry: HistoryEntry) -> Result<HistoryLog> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut log = load_history(path)?;
    log.entries.insert(0, entry);
    if log.entries.len() > MAX_HISTORY {
        log.entries.truncate(MAX_HISTORY);
    }
    fs::write(path, serde_json::to_string_pretty(&log)?)?;
    Ok(log)
}
