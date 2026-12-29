//! WeClean 核心库：微信桌面端缓存发现、安全防护、保留策略与清理执行。

pub mod category;
pub mod clean;
pub mod config;
pub mod discover;
pub mod disk;
pub mod error;
pub mod format;
pub mod history;
pub mod platform;
pub mod protect;
pub mod scan;
pub mod schedule;

pub use category::CacheCategory;
pub use clean::{
    apply, apply_with, guard_delete_path, preview, CleanPlan, CleanResult, OsRemover, Remover,
};
pub use config::{CleanConfig, DeleteMode, ScheduleConfig};
pub use discover::{discover, CleanTarget, DiscoveredRoot, DiscoveryResult, RejectedCustomPath};
pub use disk::{disk_status, DiskStatus, ThresholdDecision};
pub use error::{CoreError, Result};
pub use format::format_bytes;
pub use history::{append_history, load_history, HistoryEntry, HistoryLog};
pub use platform::{DiscoveryContext, HostPlatform};
pub use protect::{
    is_overbroad_root, is_protected_path, validate_custom_path, PROTECTED_DIR_NAMES,
};
pub use scan::{scan, ItemDisposition, ScanItem, ScanReport};
pub use schedule::{export_schedule, export_windows_powershell, ScheduleExport};

/// 从系统环境加载配置并构造发现上下文。
pub fn load_runtime() -> Result<(DiscoveryContext, CleanConfig)> {
    let mut ctx = DiscoveryContext::from_system();
    let config = CleanConfig::load_from_context(&ctx)?;
    ctx.custom_paths = config.custom_paths.clone();
    Ok((ctx, config))
}
