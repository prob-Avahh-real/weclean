use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::platform::DiscoveryContext;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeleteMode {
    Trash,
    Permanent,
}

impl Default for DeleteMode {
    fn default() -> Self {
        Self::Trash
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleConfig {
    /// 0 = 周日, 1 = 周一, ..., 3 = 周三, ..., 6 = 周六
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    pub enabled: bool,
}

impl Default for ScheduleConfig {
    fn default() -> Self {
        Self {
            weekday: 3,
            hour: 10,
            minute: 0,
            enabled: false,
        }
    }
}

/// 清理策略。保护名单不在此配置中，无法通过配置关闭。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanConfig {
    /// 保留最近 N 天内访问过的小程序与缓存。
    pub retention_days: u32,
    /// 仅当可清理缓存超过该体积（MB）时才执行。
    pub min_cache_mb: Option<u64>,
    /// 仅当磁盘剩余空间低于该值（GB）时才执行。
    pub min_free_disk_gb: Option<f64>,
    /// 白名单小程序 AppID，例如 wx2f7fda52d8d031ee。
    pub whitelist_app_ids: Vec<String>,
    pub custom_paths: Vec<PathBuf>,
    pub delete_mode: DeleteMode,
    pub schedule: ScheduleConfig,
}

impl Default for CleanConfig {
    fn default() -> Self {
        Self {
            retention_days: 7,
            min_cache_mb: None,
            min_free_disk_gb: None,
            whitelist_app_ids: Vec::new(),
            custom_paths: Vec::new(),
            delete_mode: DeleteMode::Trash,
            schedule: ScheduleConfig::default(),
        }
    }
}

impl CleanConfig {
    pub fn load_or_default(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn load_from_context(ctx: &DiscoveryContext) -> Result<Self> {
        let mut cfg = Self::load_or_default(&ctx.config_path())?;
        if cfg.custom_paths.is_empty() && !ctx.custom_paths.is_empty() {
            cfg.custom_paths = ctx.custom_paths.clone();
        }
        Ok(cfg)
    }

    pub fn normalized_whitelist(&self) -> Vec<String> {
        self.whitelist_app_ids
            .iter()
            .map(|id| id.trim().to_ascii_lowercase())
            .filter(|id| !id.is_empty())
            .collect()
    }
}
