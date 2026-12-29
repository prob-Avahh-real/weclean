use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::category::CacheCategory;
use crate::config::{CleanConfig, DeleteMode};
use crate::error::{CoreError, Result};
use crate::history::{append_history, HistoryCategory, HistoryEntry};
use crate::platform::{has_symlink_between, is_real_dir, is_symlink, DiscoveryContext};
use crate::protect::is_protected_path;
use crate::scan::{allowed_roots, path_is_allowed, scan, ItemDisposition, ScanItem, ScanReport};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanPlan {
    pub dry_run: bool,
    pub delete_mode: DeleteMode,
    pub items: Vec<ScanItem>,
    pub bytes_planned: u64,
    pub files_planned: u64,
    pub skipped_protected: u64,
    pub skipped_retention: u64,
    pub skipped_whitelist: u64,
    pub threshold_blocked: bool,
    pub threshold_reason: String,
    pub scan: ScanReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanResult {
    pub dry_run: bool,
    pub delete_mode: DeleteMode,
    pub bytes_planned: u64,
    pub bytes_freed: u64,
    pub files_planned: u64,
    pub files_deleted: u64,
    pub skipped_protected: u64,
    pub errors: Vec<String>,
    pub history_id: Option<String>,
}

pub trait Remover {
    fn remove(&self, path: &Path, mode: DeleteMode) -> Result<()>;
}

pub struct OsRemover;

impl Remover for OsRemover {
    fn remove(&self, path: &Path, mode: DeleteMode) -> Result<()> {
        let meta = fs::symlink_metadata(path)?;
        if meta.file_type().is_symlink() {
            return Err(CoreError::Protected(path.to_path_buf()));
        }
        match mode {
            DeleteMode::Trash => trash::delete(path).map_err(|e| CoreError::Trash(e.to_string())),
            DeleteMode::Permanent => {
                if meta.is_dir() {
                    fs::remove_dir_all(path)?;
                } else {
                    fs::remove_file(path)?;
                }
                Ok(())
            }
        }
    }
}

pub fn preview(ctx: &DiscoveryContext, config: &CleanConfig) -> Result<CleanPlan> {
    plan(ctx, config, true)
}

pub fn apply(ctx: &DiscoveryContext, config: &CleanConfig, dry_run: bool) -> Result<CleanResult> {
    apply_with(ctx, config, dry_run, &OsRemover)
}

pub fn apply_with<R: Remover>(
    ctx: &DiscoveryContext,
    config: &CleanConfig,
    dry_run: bool,
    remover: &R,
) -> Result<CleanResult> {
    let plan = plan(ctx, config, dry_run)?;
    if !dry_run && plan.threshold_blocked {
        return Err(CoreError::ThresholdNotMet(plan.threshold_reason.clone()));
    }

    let roots = allowed_roots(ctx, &plan.scan.discovery);
    let mut bytes_freed = 0u64;
    let mut files_deleted = 0u64;
    let mut errors = Vec::new();
    let mut touched_dirs: Vec<PathBuf> = Vec::new();

    if !dry_run {
        for item in &plan.items {
            if let Err(err) = guard_delete_path(&item.path, &roots) {
                errors.push(err.to_string());
                continue;
            }
            match remover.remove(&item.path, config.delete_mode) {
                Ok(()) => {
                    bytes_freed += item.bytes;
                    files_deleted += 1;
                    if let Some(parent) = item.path.parent() {
                        touched_dirs.push(parent.to_path_buf());
                    }
                }
                Err(err) => errors.push(format!("{}: {err}", item.path.display())),
            }
        }
        prune_empty_dirs(&touched_dirs, &roots, &plan.scan.discovery.targets);
    }

    let mut categories: BTreeMap<CacheCategory, u64> = BTreeMap::new();
    for item in &plan.items {
        *categories.entry(item.category).or_insert(0) += item.bytes;
    }

    let mut entry = HistoryEntry::new(dry_run, config.delete_mode);
    entry.bytes_planned = plan.bytes_planned;
    entry.bytes_freed = if dry_run { 0 } else { bytes_freed };
    entry.files_planned = plan.files_planned;
    entry.files_deleted = files_deleted;
    entry.skipped_protected = plan.skipped_protected;
    entry.skipped_retention = plan.skipped_retention;
    entry.skipped_whitelist = plan.skipped_whitelist;
    entry.errors = errors.clone();
    entry.categories = categories
        .into_iter()
        .map(|(category, bytes)| HistoryCategory { category, bytes })
        .collect();
    let history_id = entry.id.clone();
    let _ = append_history(&ctx.history_path(), entry);

    Ok(CleanResult {
        dry_run,
        delete_mode: config.delete_mode,
        bytes_planned: plan.bytes_planned,
        bytes_freed,
        files_planned: plan.files_planned,
        files_deleted,
        skipped_protected: plan.skipped_protected,
        errors,
        history_id: Some(history_id),
    })
}

fn plan(ctx: &DiscoveryContext, config: &CleanConfig, dry_run: bool) -> Result<CleanPlan> {
    let mut ctx = ctx.clone();
    if ctx.custom_paths.is_empty() {
        ctx.custom_paths = config.custom_paths.clone();
    }
    let scan = scan(&ctx, config)?;
    let mut items = Vec::new();
    let mut skipped_protected = 0u64;
    let mut skipped_retention = 0u64;
    let mut skipped_whitelist = 0u64;

    for item in &scan.items {
        match item.disposition {
            ItemDisposition::Delete => items.push(item.clone()),
            ItemDisposition::KeepProtected => skipped_protected += 1,
            ItemDisposition::KeepRetention => skipped_retention += 1,
            ItemDisposition::KeepWhitelist => skipped_whitelist += 1,
        }
    }

    let bytes_planned = items.iter().map(|i| i.bytes).sum();
    let files_planned = items.len() as u64;
    let threshold_blocked = !scan.threshold.should_clean;

    Ok(CleanPlan {
        dry_run,
        delete_mode: config.delete_mode,
        items,
        bytes_planned,
        files_planned,
        skipped_protected,
        skipped_retention,
        skipped_whitelist,
        threshold_blocked,
        threshold_reason: scan.threshold.reason.clone(),
        scan,
    })
}

pub fn guard_delete_path(path: &Path, roots: &[PathBuf]) -> Result<()> {
    if is_protected_path(path) {
        return Err(CoreError::Protected(path.to_path_buf()));
    }
    if is_symlink(path) {
        return Err(CoreError::Protected(path.to_path_buf()));
    }
    if !path_is_allowed(path, roots) {
        return Err(CoreError::PathEscape(path.to_path_buf()));
    }
    let inside_safe_root = roots.iter().any(|root| {
        path_is_allowed(path, std::slice::from_ref(root)) && !has_symlink_between(path, root)
    });
    if !inside_safe_root {
        return Err(CoreError::PathEscape(path.to_path_buf()));
    }
    Ok(())
}

fn prune_empty_dirs(dirs: &[PathBuf], roots: &[PathBuf], targets: &[crate::discover::CleanTarget]) {
    let target_roots: Vec<PathBuf> = targets.iter().map(|t| t.path.clone()).collect();
    let mut candidates = dirs.to_vec();
    candidates.sort();
    candidates.dedup();
    candidates.sort_by_key(|p| std::cmp::Reverse(p.components().count()));

    for dir in candidates {
        let mut current = dir;
        loop {
            if target_roots.iter().any(|t| t == &current) {
                break;
            }
            if !path_is_allowed(&current, roots)
                || is_protected_path(&current)
                || is_symlink(&current)
                || !is_real_dir(&current)
            {
                break;
            }
            match fs::read_dir(&current) {
                Ok(mut iter) => {
                    if iter.next().is_some() {
                        break;
                    }
                }
                Err(_) => break,
            }
            if fs::remove_dir(&current).is_err() {
                break;
            }
            match current.parent() {
                Some(parent) => current = parent.to_path_buf(),
                None => break,
            }
        }
    }
}
