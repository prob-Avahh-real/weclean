use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::category::CacheCategory;
use crate::config::CleanConfig;
use crate::discover::{discover, CleanTarget, DiscoveryResult};
use crate::disk::{disk_status, evaluate_thresholds, DiskStatus, ThresholdDecision};
use crate::error::Result;
use crate::platform::{is_real_dir, is_real_file, is_symlink, is_within, DiscoveryContext};
use crate::protect::{is_protected_path, should_skip_dir};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemDisposition {
    Delete,
    KeepRetention,
    KeepWhitelist,
    KeepProtected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanItem {
    pub path: PathBuf,
    pub category: CacheCategory,
    pub bytes: u64,
    pub app_id: Option<String>,
    pub last_access_unix: Option<i64>,
    pub disposition: ItemDisposition,
    pub root_label: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CategoryBreakdown {
    pub category: String,
    pub label: String,
    pub total_bytes: u64,
    pub deletable_bytes: u64,
    pub file_count: u64,
    pub deletable_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanReport {
    pub discovery: DiscoveryResult,
    pub items: Vec<ScanItem>,
    pub categories: Vec<CategoryBreakdown>,
    pub total_bytes: u64,
    pub deletable_bytes: u64,
    pub protected_bytes: u64,
    pub retained_bytes: u64,
    pub whitelist_bytes: u64,
    pub disk: DiskStatus,
    pub threshold: ThresholdDecision,
}

pub fn scan(ctx: &DiscoveryContext, config: &CleanConfig) -> Result<ScanReport> {
    let mut ctx = ctx.clone();
    if ctx.custom_paths.is_empty() {
        ctx.custom_paths = config.custom_paths.clone();
    }
    let discovery = discover(&ctx);
    let whitelist = config.normalized_whitelist();
    let cutoff = retention_cutoff(config.retention_days);

    let mut items = Vec::new();
    let mut mini_program_access: BTreeMap<String, SystemTime> = BTreeMap::new();

    for target in &discovery.targets {
        collect_target_items(
            target,
            &whitelist,
            cutoff,
            &mut items,
            &mut mini_program_access,
        )?;
    }

    apply_miniprogram_retention(&mut items, &mini_program_access, cutoff, &whitelist);

    let mut categories = empty_breakdown();
    let mut total_bytes = 0u64;
    let mut deletable_bytes = 0u64;
    let mut protected_bytes = 0u64;
    let mut retained_bytes = 0u64;
    let mut whitelist_bytes = 0u64;

    for item in &items {
        total_bytes += item.bytes;
        let slot = categories
            .get_mut(item.category.as_str())
            .expect("category slot");
        slot.total_bytes += item.bytes;
        slot.file_count += 1;
        match item.disposition {
            ItemDisposition::Delete => {
                deletable_bytes += item.bytes;
                slot.deletable_bytes += item.bytes;
                slot.deletable_count += 1;
            }
            ItemDisposition::KeepProtected => protected_bytes += item.bytes,
            ItemDisposition::KeepRetention => retained_bytes += item.bytes,
            ItemDisposition::KeepWhitelist => whitelist_bytes += item.bytes,
        }
    }

    let disk = disk_status(&ctx.home)?;
    let threshold = evaluate_thresholds(config, deletable_bytes, &disk);

    Ok(ScanReport {
        discovery,
        items,
        categories: categories.into_values().collect(),
        total_bytes,
        deletable_bytes,
        protected_bytes,
        retained_bytes,
        whitelist_bytes,
        disk,
        threshold,
    })
}

fn collect_target_items(
    target: &CleanTarget,
    whitelist: &[String],
    cutoff: Option<SystemTime>,
    items: &mut Vec<ScanItem>,
    mini_program_access: &mut BTreeMap<String, SystemTime>,
) -> Result<()> {
    if is_symlink(&target.path) {
        return Ok(());
    }
    if is_real_file(&target.path) {
        push_file_item(
            target,
            &target.path,
            whitelist,
            cutoff,
            items,
            mini_program_access,
        )?;
        return Ok(());
    }
    if !is_real_dir(&target.path) {
        return Ok(());
    }

    for entry in WalkDir::new(&target.path)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.file_type().is_symlink() {
                return false;
            }
            // 跳过受保护子目录，但仍进入目标根本身，以便把误配置路径中的数据库标记为受保护。
            if e.file_type().is_dir() && e.depth() > 0 && should_skip_dir(e.path()) {
                return false;
            }
            true
        })
    {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        if !entry.file_type().is_file() {
            continue;
        }
        push_file_item(
            target,
            entry.path(),
            whitelist,
            cutoff,
            items,
            mini_program_access,
        )?;
    }
    Ok(())
}

fn push_file_item(
    target: &CleanTarget,
    path: &Path,
    whitelist: &[String],
    cutoff: Option<SystemTime>,
    items: &mut Vec<ScanItem>,
    mini_program_access: &mut BTreeMap<String, SystemTime>,
) -> Result<()> {
    if !is_within(path, &target.path) {
        items.push(ScanItem {
            path: path.to_path_buf(),
            category: target.category,
            bytes: 0,
            app_id: extract_app_id(path),
            last_access_unix: None,
            disposition: ItemDisposition::KeepProtected,
            root_label: target.root_label.clone(),
        });
        return Ok(());
    }

    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => return Ok(()),
    };
    if meta.file_type().is_symlink() {
        return Ok(());
    }

    let bytes = meta.len();
    let accessed = last_access(&meta);
    let app_id = extract_app_id(path);
    if let (Some(id), Some(ts)) = (&app_id, accessed) {
        mini_program_access
            .entry(id.clone())
            .and_modify(|old| {
                if ts > *old {
                    *old = ts;
                }
            })
            .or_insert(ts);
    }

    let disposition = if is_protected_path(path) {
        ItemDisposition::KeepProtected
    } else if app_id
        .as_ref()
        .map(|id| whitelist.iter().any(|w| w == id))
        .unwrap_or(false)
    {
        ItemDisposition::KeepWhitelist
    } else if !target.mini_program_scope {
        if is_recent(accessed, cutoff) {
            ItemDisposition::KeepRetention
        } else {
            ItemDisposition::Delete
        }
    } else if app_id.is_none() {
        // 小程序根目录中尚未归属到 AppID 的文件，稍后按目录整体保留策略再判定。
        if is_recent(accessed, cutoff) {
            ItemDisposition::KeepRetention
        } else {
            ItemDisposition::Delete
        }
    } else {
        ItemDisposition::Delete
    };

    items.push(ScanItem {
        path: path.to_path_buf(),
        category: target.category,
        bytes,
        app_id,
        last_access_unix: accessed.and_then(system_time_to_unix),
        disposition,
        root_label: target.root_label.clone(),
    });
    Ok(())
}

fn apply_miniprogram_retention(
    items: &mut [ScanItem],
    access: &BTreeMap<String, SystemTime>,
    cutoff: Option<SystemTime>,
    whitelist: &[String],
) {
    for item in items.iter_mut() {
        if item.disposition == ItemDisposition::KeepProtected {
            continue;
        }
        let Some(app_id) = item.app_id.as_ref() else {
            continue;
        };
        if whitelist.iter().any(|w| w == app_id) {
            item.disposition = ItemDisposition::KeepWhitelist;
            continue;
        }
        if let Some(ts) = access.get(app_id) {
            if is_recent(Some(*ts), cutoff) {
                item.disposition = ItemDisposition::KeepRetention;
            } else if item.disposition != ItemDisposition::KeepWhitelist {
                item.disposition = ItemDisposition::Delete;
            }
        }
    }
}

pub fn extract_app_id(path: &Path) -> Option<String> {
    for component in path.components() {
        let name = component.as_os_str().to_string_lossy();
        if is_miniprogram_id(&name) {
            return Some(name.to_ascii_lowercase());
        }
    }
    None
}

pub fn is_miniprogram_id(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.len() == 18
        && lower.starts_with("wx")
        && lower.chars().skip(2).all(|c| c.is_ascii_hexdigit())
}

fn last_access(meta: &fs::Metadata) -> Option<SystemTime> {
    let accessed = meta.accessed().ok();
    let modified = meta.modified().ok();
    match (accessed, modified) {
        (Some(a), Some(m)) => Some(a.max(m)),
        (Some(a), None) => Some(a),
        (None, Some(m)) => Some(m),
        (None, None) => None,
    }
}

fn retention_cutoff(days: u32) -> Option<SystemTime> {
    if days == 0 {
        return None;
    }
    SystemTime::now().checked_sub(Duration::from_secs(u64::from(days) * 24 * 3600))
}

fn is_recent(ts: Option<SystemTime>, cutoff: Option<SystemTime>) -> bool {
    match (ts, cutoff) {
        (_, None) => false,
        (Some(ts), Some(cutoff)) => ts >= cutoff,
        (None, Some(_)) => true,
    }
}

fn system_time_to_unix(ts: SystemTime) -> Option<i64> {
    ts.duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}

fn empty_breakdown() -> BTreeMap<String, CategoryBreakdown> {
    CacheCategory::all()
        .into_iter()
        .map(|c| {
            (
                c.as_str().to_string(),
                CategoryBreakdown {
                    category: c.as_str().to_string(),
                    label: c.label_zh().to_string(),
                    total_bytes: 0,
                    deletable_bytes: 0,
                    file_count: 0,
                    deletable_count: 0,
                },
            )
        })
        .collect()
}

pub fn allowed_roots(_ctx: &DiscoveryContext, discovery: &DiscoveryResult) -> Vec<PathBuf> {
    let mut roots: BTreeSet<PathBuf> = BTreeSet::new();
    for root in &discovery.roots {
        if root.exists && !is_symlink(&root.path) {
            roots.insert(root.path.clone());
        }
    }
    for target in &discovery.targets {
        if !is_symlink(&target.path) {
            roots.insert(target.path.clone());
        }
    }
    roots.into_iter().collect()
}

pub fn path_is_allowed(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| is_within(path, root))
}
