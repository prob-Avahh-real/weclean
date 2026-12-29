use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::category::CacheCategory;
use crate::platform::{is_real_dir, is_real_file, DiscoveryContext, HostPlatform};
use crate::protect::{should_skip_dir, validate_custom_path};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredRoot {
    pub path: PathBuf,
    pub label: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanTarget {
    pub path: PathBuf,
    pub category: CacheCategory,
    pub root_label: String,
    /// 小程序目录会按 AppID 做保留天数与白名单过滤。
    pub mini_program_scope: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RejectedCustomPath {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryResult {
    pub platform: HostPlatform,
    pub roots: Vec<DiscoveredRoot>,
    pub targets: Vec<CleanTarget>,
    #[serde(default)]
    pub rejected_custom_paths: Vec<RejectedCustomPath>,
}

pub fn discover(ctx: &DiscoveryContext) -> DiscoveryResult {
    let mut roots = Vec::new();
    let mut targets = Vec::new();

    match ctx.platform {
        HostPlatform::Macos => discover_macos(ctx, &mut roots, &mut targets),
        HostPlatform::Windows => discover_windows(ctx, &mut roots, &mut targets),
        HostPlatform::Other => {
            // Linux 开发机上同时探测两种布局，便于本地测试；生产目标仍是 macOS / Windows。
            discover_macos(ctx, &mut roots, &mut targets);
            discover_windows(ctx, &mut roots, &mut targets);
        }
    }

    let allowed_roots: Vec<PathBuf> = roots
        .iter()
        .filter(|root| root.exists)
        .map(|root| root.path.clone())
        .collect();
    let mut rejected_custom_paths = Vec::new();

    for custom in &ctx.custom_paths {
        match validate_custom_path(custom, ctx, &allowed_roots) {
            Ok(canonical) => {
                push_root(&mut roots, &canonical, "自定义路径");
                targets.push(CleanTarget {
                    mini_program_scope: looks_like_miniprogram_dir(&canonical),
                    path: canonical,
                    category: CacheCategory::Custom,
                    root_label: "自定义路径".into(),
                });
            }
            Err(reason) => {
                rejected_custom_paths.push(RejectedCustomPath {
                    path: custom.clone(),
                    reason,
                });
            }
        }
    }

    dedup_targets(&mut targets);
    DiscoveryResult {
        platform: ctx.platform,
        roots,
        targets,
        rejected_custom_paths,
    }
}

fn discover_macos(
    ctx: &DiscoveryContext,
    roots: &mut Vec<DiscoveredRoot>,
    targets: &mut Vec<CleanTarget>,
) {
    let data = ctx.macos_container_data();
    push_root(roots, &data, "macOS 微信容器");

    let app_support = data
        .join("Library")
        .join("Application Support")
        .join("com.tencent.xinWeChat");
    push_root(roots, &app_support, "macOS Application Support");

    let caches = data.join("Library").join("Caches");
    push_root(roots, &caches, "macOS Library/Caches");
    let data_caches = data.join("Caches");
    push_root(roots, &data_caches, "macOS Data/Caches");

    add_if_exists(
        targets,
        data.join(".wxapplet").join("Applet"),
        CacheCategory::MiniProgram,
        "macOS .wxapplet/Applet",
        true,
    );
    add_if_exists(
        targets,
        data.join(".wxapplet").join("WMPF"),
        CacheCategory::MiniProgram,
        "macOS .wxapplet/WMPF",
        true,
    );
    add_if_exists(
        targets,
        data.join(".wxapplet").join("packages"),
        CacheCategory::MiniProgram,
        "macOS .wxapplet/packages",
        true,
    );
    add_if_exists(
        targets,
        data.join(".wxapplet").join("WmpfCache"),
        CacheCategory::MiniProgram,
        "macOS .wxapplet/WmpfCache",
        true,
    );
    add_if_exists(
        targets,
        data.join(".wxapplet").join("WeAppOld"),
        CacheCategory::MiniProgram,
        "macOS .wxapplet/WeAppOld",
        true,
    );
    add_if_exists(
        targets,
        data.join(".wxapplet").join("cache"),
        CacheCategory::Cache,
        "macOS .wxapplet/cache",
        false,
    );
    add_if_exists(
        targets,
        data.join(".wxapplet").join("web"),
        CacheCategory::Cache,
        "macOS .wxapplet/web",
        false,
    );
    add_if_exists(
        targets,
        data.join(".wxapplet").join("xlog"),
        CacheCategory::Logs,
        "macOS .wxapplet/xlog",
        false,
    );
    add_if_exists(
        targets,
        data.join("Documents")
            .join("app_data")
            .join("radium")
            .join("WmpfCache"),
        CacheCategory::MiniProgram,
        "macOS radium/WmpfCache",
        true,
    );
    add_if_exists(
        targets,
        caches.clone(),
        CacheCategory::Cache,
        "macOS Library/Caches",
        false,
    );
    add_if_exists(
        targets,
        data_caches,
        CacheCategory::Cache,
        "macOS Data/Caches",
        false,
    );
    add_if_exists(
        targets,
        data.join("Library").join("Logs"),
        CacheCategory::Logs,
        "macOS Library/Logs",
        false,
    );
    add_if_exists(
        targets,
        data.join("tmp"),
        CacheCategory::Temp,
        "macOS tmp",
        false,
    );
    add_if_exists(
        targets,
        data.join("Documents").join("cacheDir"),
        CacheCategory::Cache,
        "macOS Documents/cacheDir",
        false,
    );

    collect_named_targets(&app_support, "macOS Application Support", targets, 6);
    collect_account_temp_targets(
        &data.join("Documents").join("xwechat_files"),
        "macOS xwechat_files",
        targets,
    );
}

fn discover_windows(
    ctx: &DiscoveryContext,
    roots: &mut Vec<DiscoveredRoot>,
    targets: &mut Vec<CleanTarget>,
) {
    let wechat_files = ctx.documents.join("WeChat Files");
    push_root(roots, &wechat_files, "Windows WeChat Files");
    add_if_exists(
        targets,
        wechat_files.join("Applet"),
        CacheCategory::MiniProgram,
        "Windows WeChat Files/Applet",
        true,
    );
    add_if_exists(
        targets,
        wechat_files.join("WMPF"),
        CacheCategory::MiniProgram,
        "Windows WeChat Files/WMPF",
        true,
    );
    add_if_exists(
        targets,
        wechat_files.join("WeChatAppEx"),
        CacheCategory::MiniProgram,
        "Windows WeChat Files/WeChatAppEx",
        true,
    );
    collect_named_targets(&wechat_files, "Windows WeChat Files", targets, 4);
    collect_legacy_account_applets(&wechat_files, targets);

    let legacy_app = ctx.appdata.join("Tencent").join("WeChat");
    push_root(roots, &legacy_app, "Windows AppData/Tencent/WeChat");
    add_if_exists(
        targets,
        legacy_app.join("log"),
        CacheCategory::Logs,
        "Windows WeChat/log",
        false,
    );
    add_if_exists(
        targets,
        legacy_app.join("logs"),
        CacheCategory::Logs,
        "Windows WeChat/logs",
        false,
    );
    add_if_exists(
        targets,
        legacy_app.join("temp"),
        CacheCategory::Temp,
        "Windows WeChat/temp",
        false,
    );
    add_if_exists(
        targets,
        legacy_app.join("Temp"),
        CacheCategory::Temp,
        "Windows WeChat/Temp",
        false,
    );
    collect_xplugin_cache_targets(
        &legacy_app.join("XPlugin"),
        "Windows WeChat/XPlugin",
        targets,
    );
    collect_named_targets(&legacy_app, "Windows Tencent/WeChat", targets, 5);

    let xwechat = ctx.appdata.join("Tencent").join("xwechat");
    push_root(roots, &xwechat, "Windows AppData/Tencent/xwechat");
    add_if_exists(
        targets,
        xwechat.join("log"),
        CacheCategory::Logs,
        "Windows xwechat/log",
        false,
    );
    add_if_exists(
        targets,
        xwechat.join("radium").join("cache"),
        CacheCategory::Cache,
        "Windows xwechat/radium/cache",
        false,
    );
    collect_radium_applets(&xwechat.join("radium"), targets);
    collect_profile_caches(
        &xwechat.join("radium").join("web").join("profiles"),
        targets,
    );
    collect_xplugin_cache_targets(&xwechat.join("xplugin"), "Windows xwechat/xplugin", targets);

    let xwechat_files = ctx.home.join("xwechat_files");
    push_root(roots, &xwechat_files, "Windows xwechat_files");
    collect_account_temp_targets(&xwechat_files, "Windows xwechat_files", targets);

    let temp_wechat = ctx.local_appdata.join("Temp").join("WeChat Files");
    push_root(roots, &temp_wechat, "Windows Temp/WeChat Files");
    add_if_exists(
        targets,
        temp_wechat,
        CacheCategory::Temp,
        "Windows Temp/WeChat Files",
        false,
    );
}

fn collect_legacy_account_applets(wechat_files: &Path, targets: &mut Vec<CleanTarget>) {
    let Ok(entries) = fs::read_dir(wechat_files) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !is_real_dir(&path) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(
            name.to_ascii_lowercase().as_str(),
            "applet" | "wmpf" | "wechatappex" | "all users" | "all_users"
        ) {
            continue;
        }
        add_if_exists(
            targets,
            path.join("Applet"),
            CacheCategory::MiniProgram,
            format!("Windows 账号 {name}/Applet"),
            true,
        );
    }
}

fn collect_account_temp_targets(root: &Path, label: &str, targets: &mut Vec<CleanTarget>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !is_real_dir(&path) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if matches!(name.as_str(), "all_users" | "all users" | "backup") {
            continue;
        }
        add_if_exists(
            targets,
            path.join("temp"),
            CacheCategory::Temp,
            format!("{label}/{}/temp", entry.file_name().to_string_lossy()),
            false,
        );
        add_if_exists(
            targets,
            path.join("cache"),
            CacheCategory::Cache,
            format!("{label}/{}/cache", entry.file_name().to_string_lossy()),
            false,
        );
    }
}

fn collect_radium_applets(radium: &Path, targets: &mut Vec<CleanTarget>) {
    add_if_exists(
        targets,
        radium.join("Applet"),
        CacheCategory::MiniProgram,
        "Windows radium/Applet",
        true,
    );
    let users = radium.join("users");
    let Ok(entries) = fs::read_dir(&users) else {
        return;
    };
    for entry in entries.flatten() {
        if !is_real_dir(&entry.path()) {
            continue;
        }
        let applet = entry.path().join("applet");
        add_if_exists(
            targets,
            applet,
            CacheCategory::MiniProgram,
            "Windows radium/users/applet",
            true,
        );
    }
}

fn collect_profile_caches(profiles: &Path, targets: &mut Vec<CleanTarget>) {
    let Ok(entries) = fs::read_dir(profiles) else {
        return;
    };
    for entry in entries.flatten() {
        let base = entry.path();
        if !is_real_dir(&base) {
            continue;
        }
        for name in [
            "Cache",
            "Code Cache",
            "GPUCache",
            "DawnCache",
            "ShaderCache",
        ] {
            add_if_exists(
                targets,
                base.join(name),
                CacheCategory::Cache,
                format!("Windows web profile {name}"),
                false,
            );
        }
    }
}

fn collect_xplugin_cache_targets(xplugin: &Path, label: &str, targets: &mut Vec<CleanTarget>) {
    if !is_real_dir(xplugin) {
        return;
    }
    // 只收集插件目录中的 cache/log/temp，绝不把整个 XPlugin 运行时当作可删目标。
    for entry in WalkDir::new(xplugin)
        .max_depth(6)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !should_skip_dir(e.path()))
        .flatten()
    {
        if !entry.file_type().is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let category = match name.as_str() {
            "cache" | "caches" | "code cache" | "gpucache" => CacheCategory::Cache,
            "log" | "logs" | "xlog" => CacheCategory::Logs,
            "temp" | "tmp" => CacheCategory::Temp,
            "applet" | "wmpfcache" => CacheCategory::MiniProgram,
            _ => continue,
        };
        targets.push(CleanTarget {
            path: entry.path().to_path_buf(),
            category,
            root_label: label.to_string(),
            mini_program_scope: category == CacheCategory::MiniProgram,
        });
    }
}

fn collect_named_targets(
    root: &Path,
    label: &str,
    targets: &mut Vec<CleanTarget>,
    max_depth: usize,
) {
    if !is_real_dir(root) {
        return;
    }
    for entry in WalkDir::new(root)
        .max_depth(max_depth)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !should_skip_dir(e.path()))
        .flatten()
    {
        if !entry.file_type().is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        let lower = name.to_ascii_lowercase();
        let (category, mini) = match lower.as_str() {
            "applet" | "wmpf" | "wechatappex" | "wmpfcache" | "packages" | "weappold" => {
                (CacheCategory::MiniProgram, true)
            }
            "xweb" | "caches" | "cache" => (CacheCategory::Cache, false),
            "logs" | "log" | "xlog" => (CacheCategory::Logs, false),
            "temp" | "tmp" => (CacheCategory::Temp, false),
            _ => continue,
        };
        targets.push(CleanTarget {
            path: entry.path().to_path_buf(),
            category,
            root_label: label.to_string(),
            mini_program_scope: mini,
        });
    }
}

fn looks_like_miniprogram_dir(path: &Path) -> bool {
    path.file_name()
        .map(|n| {
            matches!(
                n.to_string_lossy().to_ascii_lowercase().as_str(),
                "applet" | "wmpf" | "wechatappex" | "packages" | "wmpfcache"
            )
        })
        .unwrap_or(false)
}

fn add_if_exists(
    targets: &mut Vec<CleanTarget>,
    path: PathBuf,
    category: CacheCategory,
    label: impl Into<String>,
    mini_program_scope: bool,
) {
    if is_real_dir(&path) || is_real_file(&path) {
        targets.push(CleanTarget {
            path,
            category,
            root_label: label.into(),
            mini_program_scope,
        });
    }
}

fn push_root(roots: &mut Vec<DiscoveredRoot>, path: &Path, label: &str) {
    roots.push(DiscoveredRoot {
        path: path.to_path_buf(),
        label: label.to_string(),
        exists: is_real_dir(path) || is_real_file(path),
    });
}

fn dedup_targets(targets: &mut Vec<CleanTarget>) {
    let mut seen = BTreeSet::new();
    targets.retain(|t| seen.insert(t.path.clone()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::DiscoveryContext;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn discovers_macos_layout() {
        let dir = tempdir().unwrap();
        let ctx = DiscoveryContext::macos_fixture(dir.path());
        let data = ctx.macos_container_data();
        fs::create_dir_all(data.join(".wxapplet").join("Applet")).unwrap();
        fs::create_dir_all(data.join("Library").join("Caches")).unwrap();
        fs::create_dir_all(
            data.join("Library")
                .join("Application Support")
                .join("com.tencent.xinWeChat")
                .join("Applet"),
        )
        .unwrap();

        let result = discover(&ctx);
        assert!(result
            .targets
            .iter()
            .any(|t| t.path.ends_with("Applet") && t.category == CacheCategory::MiniProgram));
        assert!(result
            .targets
            .iter()
            .any(|t| t.path.ends_with("Caches") && t.category == CacheCategory::Cache));
    }
}
