use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::CleanConfig;
use crate::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskStatus {
    pub path: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThresholdDecision {
    pub cache_bytes: u64,
    pub free_bytes: u64,
    pub min_cache_bytes: Option<u64>,
    pub min_free_bytes: Option<u64>,
    pub should_clean: bool,
    pub reason: String,
}

pub fn disk_status(path: &Path) -> Result<DiskStatus> {
    let probe = if path.exists() {
        path.to_path_buf()
    } else {
        path.parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| Path::new(".").to_path_buf())
    };
    let total = fs4::total_space(&probe).unwrap_or(0);
    let free = fs4::available_space(&probe).unwrap_or(0);
    Ok(DiskStatus {
        path: probe.display().to_string(),
        total_bytes: total,
        free_bytes: free,
    })
}

pub fn evaluate_thresholds(
    config: &CleanConfig,
    cache_bytes: u64,
    disk: &DiskStatus,
) -> ThresholdDecision {
    let min_cache_bytes = config.min_cache_mb.map(|mb| mb.saturating_mul(1024 * 1024));
    let min_free_bytes = config
        .min_free_disk_gb
        .map(|gb| (gb * 1024.0 * 1024.0 * 1024.0) as u64);

    if min_cache_bytes.is_none() && min_free_bytes.is_none() {
        return ThresholdDecision {
            cache_bytes,
            free_bytes: disk.free_bytes,
            min_cache_bytes,
            min_free_bytes,
            should_clean: true,
            reason: "未设置体积或剩余空间阈值，允许清理。".into(),
        };
    }

    let cache_hit = min_cache_bytes
        .map(|limit| cache_bytes >= limit)
        .unwrap_or(false);
    let free_hit = min_free_bytes
        .map(|limit| disk.free_bytes > 0 && disk.free_bytes <= limit)
        .unwrap_or(false);

    let should_clean = cache_hit || free_hit;
    let reason = if should_clean {
        if cache_hit && free_hit {
            "缓存体积与剩余磁盘空间均已达到触发条件。".into()
        } else if cache_hit {
            "可清理缓存已超过设定体积阈值。".into()
        } else {
            "磁盘剩余空间已低于设定阈值。".into()
        }
    } else {
        "未达到清理阈值：缓存未超过设定体积，且剩余磁盘空间仍充足。".into()
    };

    ThresholdDecision {
        cache_bytes,
        free_bytes: disk.free_bytes,
        min_cache_bytes,
        min_free_bytes,
        should_clean,
        reason,
    }
}
