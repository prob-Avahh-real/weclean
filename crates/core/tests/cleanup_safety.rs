use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use std::fs::FileTimes;
use tempfile::TempDir;
use weclean_core::scan::ItemDisposition;
use weclean_core::{
    apply, discover, preview, scan, CleanConfig, DeleteMode, DiscoveryContext, HostPlatform,
};

fn write_sized(path: &Path, size: usize) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut file = File::create(path).unwrap();
    file.write_all(&vec![b'x'; size]).unwrap();
}

fn age_path(path: &Path, days: u64) {
    let past = SystemTime::now() - Duration::from_secs(days * 24 * 3600 + 60);
    let times = FileTimes::new().set_accessed(past).set_modified(past);
    if path.is_dir() {
        for entry in walkdir_paths(path) {
            if let Ok(file) = File::open(&entry) {
                let _ = file.set_times(times);
            }
        }
    }
    if let Ok(file) = File::open(path) {
        let _ = file.set_times(times);
    }
}

fn walkdir_paths(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                out.extend(walkdir_paths(&p));
            }
            out.push(p);
        }
    }
    out
}

fn macos_tree() -> (TempDir, DiscoveryContext) {
    let dir = TempDir::new().unwrap();
    let ctx = DiscoveryContext::macos_fixture(dir.path());
    let data = ctx.macos_container_data();

    write_sized(
        &data
            .join(".wxapplet")
            .join("Applet")
            .join("wx1111111111111111")
            .join("usr")
            .join("cache.bin"),
        2048,
    );
    write_sized(
        &data
            .join(".wxapplet")
            .join("Applet")
            .join("wx2222222222222222")
            .join("usr")
            .join("old.bin"),
        4096,
    );
    write_sized(
        &data
            .join("Library")
            .join("Caches")
            .join("ImageCache")
            .join("a.bin"),
        1024,
    );
    write_sized(&data.join("Caches").join("legacy.cache"), 512);
    write_sized(
        &data
            .join("Library")
            .join("Application Support")
            .join("com.tencent.xinWeChat")
            .join("2.0")
            .join("Applet")
            .join("wx3333333333333333")
            .join("pkg.bin"),
        256,
    );
    write_sized(&data.join("Library").join("Logs").join("wechat.log"), 128);
    write_sized(&data.join("tmp").join("scratch.tmp"), 64);

    // 聊天数据库与用户文件：必须始终保留。
    write_sized(
        &data
            .join("Documents")
            .join("xwechat_files")
            .join("wxid_demo")
            .join("Msg")
            .join("MSG0.db"),
        8192,
    );
    write_sized(
        &data
            .join("Documents")
            .join("xwechat_files")
            .join("wxid_demo")
            .join("db_storage")
            .join("message")
            .join("message_0.db"),
        8192,
    );
    write_sized(
        &data
            .join("Library")
            .join("Application Support")
            .join("com.tencent.xinWeChat")
            .join("2.0")
            .join("abcd")
            .join("Msg")
            .join("MSG0.db"),
        4096,
    );
    write_sized(
        &data
            .join("Documents")
            .join("xwechat_files")
            .join("wxid_demo")
            .join("msg")
            .join("file")
            .join("saved.pdf"),
        1024,
    );

    (dir, ctx)
}

fn windows_tree() -> (TempDir, DiscoveryContext) {
    let dir = TempDir::new().unwrap();
    let ctx = DiscoveryContext::windows_fixture(dir.path());

    write_sized(
        &ctx.documents
            .join("WeChat Files")
            .join("Applet")
            .join("wxaaaaaaaaaaaaaaaa")
            .join("usr")
            .join("cache.bin"),
        3000,
    );
    write_sized(
        &ctx.documents
            .join("WeChat Files")
            .join("wxid_demo")
            .join("Applet")
            .join("wxbbbbbbbbbbbbbbbb")
            .join("usr")
            .join("old.bin"),
        1500,
    );
    write_sized(
        &ctx.documents
            .join("WeChat Files")
            .join("wxid_demo")
            .join("Msg")
            .join("MSG0.db"),
        9000,
    );
    write_sized(
        &ctx.documents
            .join("WeChat Files")
            .join("wxid_demo")
            .join("FileStorage")
            .join("File")
            .join("合同.pdf"),
        2000,
    );
    write_sized(
        &ctx.appdata
            .join("Tencent")
            .join("WeChat")
            .join("XPlugin")
            .join("Plugins")
            .join("RadiumWMPF")
            .join("cache")
            .join("x.bin"),
        700,
    );
    write_sized(
        &ctx.appdata
            .join("Tencent")
            .join("WeChat")
            .join("log")
            .join("client.log"),
        80,
    );
    write_sized(
        &ctx.appdata
            .join("Tencent")
            .join("xwechat")
            .join("radium")
            .join("users")
            .join("profile1")
            .join("applet")
            .join("wxcccccccccccccccc")
            .join("pkg.bin"),
        640,
    );
    write_sized(
        &ctx.home
            .join("xwechat_files")
            .join("wxid_demo")
            .join("temp")
            .join("t.tmp"),
        32,
    );
    write_sized(
        &ctx.home
            .join("xwechat_files")
            .join("all_users")
            .join("login")
            .join("key_info.db"),
        128,
    );

    (dir, ctx)
}

fn aged_config() -> CleanConfig {
    CleanConfig {
        retention_days: 0,
        delete_mode: DeleteMode::Permanent,
        ..CleanConfig::default()
    }
}

#[test]
fn macos_path_discovery_finds_miniprogram_and_caches() {
    let (_dir, ctx) = macos_tree();
    let result = discover(&ctx);
    assert_eq!(result.platform, HostPlatform::Macos);
    assert!(result
        .roots
        .iter()
        .any(|r| r.exists && r.label.contains("容器")));
    assert!(result.targets.iter().any(|t| t.path.ends_with("Applet")));
    assert!(result
        .targets
        .iter()
        .any(|t| t.path.ends_with("Caches") || t.path.ends_with("ImageCache")));
    assert!(result.targets.iter().any(|t| t.path.ends_with("Logs")));
}

#[test]
fn windows_path_discovery_finds_applet_xplugin_and_logs() {
    let (_dir, ctx) = windows_tree();
    let result = discover(&ctx);
    assert_eq!(result.platform, HostPlatform::Windows);
    assert!(result
        .targets
        .iter()
        .any(|t| t.path.ends_with("Applet") || t.root_label.contains("Applet")));
    assert!(result
        .targets
        .iter()
        .any(|t| t.path.to_string_lossy().contains("XPlugin")));
    assert!(result.targets.iter().any(|t| t.path.ends_with("log")));
}

#[test]
fn byte_counting_matches_written_sizes() {
    let (_dir, ctx) = macos_tree();
    let mut config = aged_config();
    config.retention_days = 3650;
    let report = scan(&ctx, &config).unwrap();
    let applet_bytes: u64 = report
        .items
        .iter()
        .filter(|i| {
            i.path.to_string_lossy().contains(".wxapplet/Applet")
                || i.path.to_string_lossy().contains(".wxapplet\\Applet")
        })
        .map(|i| i.bytes)
        .sum();
    assert_eq!(applet_bytes, 2048 + 4096);

    let cache_item = report
        .items
        .iter()
        .find(|i| i.path.ends_with("legacy.cache"))
        .expect("Data/Caches file");
    assert_eq!(cache_item.bytes, 512);
}

#[test]
fn chat_databases_are_never_deleted_even_if_custom_path_points_at_them() {
    let (_dir, mut ctx) = macos_tree();
    let msg_dir = ctx
        .macos_container_data()
        .join("Documents")
        .join("xwechat_files")
        .join("wxid_demo")
        .join("Msg");
    let db = msg_dir.join("MSG0.db");
    let account = msg_dir.parent().unwrap().to_path_buf();
    ctx.custom_paths = vec![msg_dir.clone(), db.clone(), account];

    let mut config = aged_config();
    config.custom_paths = ctx.custom_paths.clone();
    config.retention_days = 0;

    let report = scan(&ctx, &config).unwrap();
    assert!(
        report.items.iter().any(|i| {
            i.path.ends_with("MSG0.db") && i.disposition == ItemDisposition::KeepProtected
        }) || !report
            .items
            .iter()
            .any(|i| i.path.ends_with("MSG0.db") && i.disposition == ItemDisposition::Delete)
    );

    let result = apply(&ctx, &config, false).unwrap();
    assert!(db.exists(), "MSG0.db must survive cleanup");
    assert!(ctx
        .macos_container_data()
        .join("Documents")
        .join("xwechat_files")
        .join("wxid_demo")
        .join("db_storage")
        .join("message")
        .join("message_0.db")
        .exists());
    assert!(ctx
        .macos_container_data()
        .join("Documents")
        .join("xwechat_files")
        .join("wxid_demo")
        .join("msg")
        .join("file")
        .join("saved.pdf")
        .exists());
    assert!(result
        .errors
        .iter()
        .all(|e| !e.contains("deleted protected")));
}

#[test]
fn windows_user_files_and_login_db_survive() {
    let (_dir, ctx) = windows_tree();
    let config = aged_config();
    apply(&ctx, &config, false).unwrap();
    assert!(ctx
        .documents
        .join("WeChat Files")
        .join("wxid_demo")
        .join("Msg")
        .join("MSG0.db")
        .exists());
    assert!(ctx
        .documents
        .join("WeChat Files")
        .join("wxid_demo")
        .join("FileStorage")
        .join("File")
        .join("合同.pdf")
        .exists());
    assert!(ctx
        .home
        .join("xwechat_files")
        .join("all_users")
        .join("login")
        .join("key_info.db")
        .exists());
}

#[test]
fn retention_keeps_recent_miniprograms() {
    let (_dir, ctx) = macos_tree();
    let recent = ctx
        .macos_container_data()
        .join(".wxapplet")
        .join("Applet")
        .join("wx1111111111111111");
    let old = ctx
        .macos_container_data()
        .join(".wxapplet")
        .join("Applet")
        .join("wx2222222222222222");
    age_path(&old, 30);

    let config = CleanConfig {
        retention_days: 7,
        delete_mode: DeleteMode::Permanent,
        ..CleanConfig::default()
    };
    let report = scan(&ctx, &config).unwrap();
    let recent_item = report
        .items
        .iter()
        .find(|i| i.path.starts_with(&recent) && i.path.ends_with("cache.bin"))
        .unwrap();
    let old_item = report
        .items
        .iter()
        .find(|i| i.path.starts_with(&old) && i.path.ends_with("old.bin"))
        .unwrap();
    assert_eq!(recent_item.disposition, ItemDisposition::KeepRetention);
    assert_eq!(old_item.disposition, ItemDisposition::Delete);

    apply(&ctx, &config, false).unwrap();
    assert!(recent.join("usr").join("cache.bin").exists());
    assert!(!old.join("usr").join("old.bin").exists());
}

#[test]
fn whitelist_keeps_specified_miniprogram() {
    let (_dir, ctx) = macos_tree();
    let kept = ctx
        .macos_container_data()
        .join(".wxapplet")
        .join("Applet")
        .join("wx2222222222222222");
    age_path(&kept, 40);
    age_path(
        &ctx.macos_container_data()
            .join(".wxapplet")
            .join("Applet")
            .join("wx1111111111111111"),
        40,
    );

    let config = CleanConfig {
        retention_days: 7,
        whitelist_app_ids: vec!["wx2222222222222222".into()],
        delete_mode: DeleteMode::Permanent,
        ..CleanConfig::default()
    };
    apply(&ctx, &config, false).unwrap();
    assert!(kept.join("usr").join("old.bin").exists());
    assert!(!ctx
        .macos_container_data()
        .join(".wxapplet")
        .join("Applet")
        .join("wx1111111111111111")
        .join("usr")
        .join("cache.bin")
        .exists());
}

#[test]
fn dry_run_does_not_delete_anything() {
    let (_dir, ctx) = macos_tree();
    let cache = ctx
        .macos_container_data()
        .join(".wxapplet")
        .join("Applet")
        .join("wx2222222222222222")
        .join("usr")
        .join("old.bin");
    age_path(cache.parent().unwrap().parent().unwrap(), 30);

    let config = aged_config();
    let plan = preview(&ctx, &config).unwrap();
    assert!(plan.files_planned > 0);
    let result = apply(&ctx, &config, true).unwrap();
    assert!(result.dry_run);
    assert_eq!(result.files_deleted, 0);
    assert!(cache.exists());
    assert!(ctx.history_path().exists());
}

#[test]
fn real_cleanup_removes_cache_and_keeps_databases() {
    let (_dir, ctx) = windows_tree();
    let cache = ctx
        .documents
        .join("WeChat Files")
        .join("Applet")
        .join("wxaaaaaaaaaaaaaaaa")
        .join("usr")
        .join("cache.bin");
    let plugin_cache = ctx
        .appdata
        .join("Tencent")
        .join("WeChat")
        .join("XPlugin")
        .join("Plugins")
        .join("RadiumWMPF")
        .join("cache")
        .join("x.bin");
    let db = ctx
        .documents
        .join("WeChat Files")
        .join("wxid_demo")
        .join("Msg")
        .join("MSG0.db");

    let config = aged_config();
    let before = scan(&ctx, &config).unwrap();
    assert!(before.deletable_bytes >= 3000);
    let result = apply(&ctx, &config, false).unwrap();
    assert!(!result.dry_run);
    assert!(result.files_deleted > 0);
    assert!(!cache.exists());
    assert!(!plugin_cache.exists());
    assert!(db.exists());
}

#[test]
fn db_file_inside_cache_dir_is_protected() {
    let (_dir, ctx) = macos_tree();
    let sneaky = ctx
        .macos_container_data()
        .join("Library")
        .join("Caches")
        .join("MSG9.db");
    write_sized(&sneaky, 100);
    let config = aged_config();
    apply(&ctx, &config, false).unwrap();
    assert!(
        sneaky.exists(),
        "database files in cache folders must be kept"
    );
}

#[test]
fn threshold_blocks_apply_when_cache_is_small() {
    let (_dir, ctx) = macos_tree();
    let mut config = aged_config();
    config.min_cache_mb = Some(10_000);
    let err = apply(&ctx, &config, false).unwrap_err();
    assert!(err.to_string().contains("阈值") || err.to_string().contains("未满足"));
    assert!(ctx
        .macos_container_data()
        .join("Library")
        .join("Caches")
        .join("ImageCache")
        .join("a.bin")
        .exists());
}
