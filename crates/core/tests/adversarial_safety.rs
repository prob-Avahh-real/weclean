use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use weclean_core::scan::ItemDisposition;
use weclean_core::{
    apply, apply_with, discover, guard_delete_path, scan, validate_custom_path, CleanConfig,
    CoreError, DeleteMode, DiscoveryContext, Remover,
};

fn write_sized(path: &Path, size: usize) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut file = File::create(path).unwrap();
    file.write_all(&vec![b'x'; size]).unwrap();
}

fn aged_config() -> CleanConfig {
    CleanConfig {
        retention_days: 0,
        delete_mode: DeleteMode::Permanent,
        ..CleanConfig::default()
    }
}

fn macos_cache_tree() -> (TempDir, DiscoveryContext, PathBuf) {
    let dir = TempDir::new().unwrap();
    let ctx = DiscoveryContext::macos_fixture(dir.path());
    let cache = ctx
        .macos_container_data()
        .join("Library")
        .join("Caches")
        .join("ok.bin");
    write_sized(&cache, 64);
    (dir, ctx, cache)
}

#[cfg(unix)]
fn symlink_dir(src: &Path, dst: &Path) {
    std::os::unix::fs::symlink(src, dst).unwrap();
}

#[cfg(unix)]
fn symlink_file(src: &Path, dst: &Path) {
    std::os::unix::fs::symlink(src, dst).unwrap();
}

#[test]
fn sqlite_sidecar_files_inside_cache_are_protected() {
    let (_dir, ctx, _) = macos_cache_tree();
    let caches = ctx.macos_container_data().join("Library").join("Caches");
    let journal = caches.join("foo.db-journal");
    let shm = caches.join("foo.sqlite-shm");
    let wal = caches.join("foo.sqlite3-wal");
    write_sized(&journal, 16);
    write_sized(&shm, 16);
    write_sized(&wal, 16);

    apply(&ctx, &aged_config(), false).unwrap();
    assert!(journal.exists(), "SQLite journal must survive");
    assert!(shm.exists(), "SQLite shm must survive");
    assert!(wal.exists(), "SQLite wal must survive");
}

#[test]
fn case_insensitive_protected_directory_names_are_kept() {
    let dir = TempDir::new().unwrap();
    let mut ctx = DiscoveryContext::macos_fixture(dir.path());
    let custom = dir.path().join("WeChat-copy");
    let chat = custom.join("MSG").join("chat.bin");
    let storage = custom.join("FILESTORAGE").join("saved.bin");
    write_sized(&chat, 32);
    write_sized(&storage, 32);
    write_sized(&custom.join("cache.bin"), 32);
    ctx.custom_paths = vec![custom.clone()];
    let mut config = aged_config();
    config.custom_paths = ctx.custom_paths.clone();

    apply(&ctx, &config, false).unwrap();
    assert!(chat.exists());
    assert!(storage.exists());
    assert!(!custom.join("cache.bin").exists());
}

#[test]
fn relative_and_overbroad_custom_paths_are_rejected() {
    let dir = TempDir::new().unwrap();
    let ctx = DiscoveryContext::macos_fixture(dir.path());
    fs::create_dir_all(dir.path().join("Desktop")).unwrap();
    write_sized(&dir.path().join("Desktop").join("thesis.txt"), 8);
    write_sized(&dir.path().join("id_rsa"), 8);
    fs::create_dir_all(ctx.macos_container_data()).unwrap();

    assert!(validate_custom_path(Path::new("."), &ctx, &[]).is_err());
    assert!(validate_custom_path(dir.path(), &ctx, &[]).is_err());
    assert!(validate_custom_path(&dir.path().join("Desktop"), &ctx, &[]).is_err());

    let mut ctx_home = ctx.clone();
    ctx_home.custom_paths = vec![dir.path().to_path_buf(), PathBuf::from(".")];
    let mut config = aged_config();
    config.custom_paths = ctx_home.custom_paths.clone();
    apply(&ctx_home, &config, false).unwrap();
    assert!(dir.path().join("id_rsa").exists());
    assert!(dir.path().join("Desktop").join("thesis.txt").exists());
}

#[test]
fn parent_directory_custom_path_cannot_escape_wechat_roots() {
    let dir = TempDir::new().unwrap();
    let mut ctx = DiscoveryContext::macos_fixture(dir.path());
    let data = ctx.macos_container_data();
    fs::create_dir_all(data.join("Documents")).unwrap();
    let secret = dir.path().join("ssh-keys").join("id_rsa");
    write_sized(&secret, 16);

    let sneaky = data
        .join("Documents")
        .join("..")
        .join("..")
        .join("..")
        .join("..")
        .join("..")
        .join("ssh-keys");
    ctx.custom_paths = vec![sneaky];
    let mut config = aged_config();
    config.custom_paths = ctx.custom_paths.clone();

    let discovery = discover(&ctx);
    assert!(discovery.rejected_custom_paths.iter().any(|item| item
        .path
        .to_string_lossy()
        .contains("ssh-keys")
        || item.path.to_string_lossy().contains("..")));
    apply(&ctx, &config, false).unwrap();
    assert!(
        secret.exists(),
        "escaped custom path must not delete ssh keys"
    );
}

#[cfg(unix)]
#[test]
fn symlink_cache_root_does_not_delete_outside_target() {
    let dir = TempDir::new().unwrap();
    let ctx = DiscoveryContext::macos_fixture(dir.path());
    let data = ctx.macos_container_data();
    let outside = dir.path().join("outside-secret");
    write_sized(&outside.join("secret.txt"), 16);
    fs::create_dir_all(data.join(".wxapplet")).unwrap();
    symlink_dir(&outside, &data.join(".wxapplet").join("Applet"));

    apply(&ctx, &aged_config(), false).unwrap();
    assert!(
        outside.join("secret.txt").exists(),
        "symlinked Applet root must not expose files outside the WeChat tree"
    );
}

#[cfg(unix)]
#[test]
fn nested_symlink_directory_and_file_are_not_followed() {
    let (_dir_guard, ctx, cache_file) = macos_cache_tree();
    let caches = ctx.macos_container_data().join("Library").join("Caches");
    let outside = ctx.home.join("nested-secret");
    write_sized(&outside.join("keep.txt"), 16);
    symlink_dir(&outside, &caches.join("escape-dir"));
    symlink_file(&outside.join("keep.txt"), &caches.join("escape-file"));

    apply(&ctx, &aged_config(), false).unwrap();
    assert!(outside.join("keep.txt").exists());
    assert!(!cache_file.exists());
    assert!(caches.join("escape-dir").exists());
    assert!(caches.join("escape-file").symlink_metadata().is_ok());
}

#[cfg(unix)]
#[test]
fn custom_symlink_path_is_rejected() {
    let dir = TempDir::new().unwrap();
    let mut ctx = DiscoveryContext::macos_fixture(dir.path());
    fs::create_dir_all(ctx.macos_container_data()).unwrap();
    let desktop = dir.path().join("Desktop");
    write_sized(&desktop.join("thesis.txt"), 8);
    let link = dir.path().join("WeChat-link");
    symlink_dir(&desktop, &link);
    ctx.custom_paths = vec![link];
    let mut config = aged_config();
    config.custom_paths = ctx.custom_paths.clone();

    apply(&ctx, &config, false).unwrap();
    assert!(desktop.join("thesis.txt").exists());
}

#[test]
fn dry_run_and_default_delete_mode_never_remove_files() {
    let (_dir, ctx, cache) = macos_cache_tree();
    let config = CleanConfig::default();
    assert_eq!(config.delete_mode, DeleteMode::Trash);
    let result = apply(&ctx, &aged_config(), true).unwrap();
    assert!(result.dry_run);
    assert_eq!(result.files_deleted, 0);
    assert!(cache.exists());
}

struct FailingTrash;

impl Remover for FailingTrash {
    fn remove(&self, _path: &Path, mode: DeleteMode) -> weclean_core::Result<()> {
        assert_eq!(mode, DeleteMode::Trash);
        Err(CoreError::Trash("simulated trash failure".into()))
    }
}

#[test]
fn trash_failure_does_not_fall_back_to_permanent_delete() {
    let (_dir, ctx, cache) = macos_cache_tree();
    let config = CleanConfig {
        retention_days: 0,
        delete_mode: DeleteMode::Trash,
        ..CleanConfig::default()
    };
    let result = apply_with(&ctx, &config, false, &FailingTrash).unwrap();
    assert!(cache.exists(), "failed trash must leave the file in place");
    assert_eq!(result.files_deleted, 0);
    assert!(!result.errors.is_empty());
}

#[test]
fn guard_rejects_protected_escaped_and_symlink_paths() {
    let (_dir, ctx, cache) = macos_cache_tree();
    let roots = vec![ctx.macos_container_data()];
    let db = ctx
        .macos_container_data()
        .join("Documents")
        .join("xwechat_files")
        .join("wxid_demo")
        .join("Msg")
        .join("MSG0.db");
    write_sized(&db, 8);

    assert!(guard_delete_path(&db, &roots).is_err());
    assert!(guard_delete_path(&ctx.home.join("outside.bin"), &roots).is_err());
    assert!(guard_delete_path(&cache, &roots).is_ok());
}

#[test]
fn scan_marks_protected_databases_even_when_they_sit_in_cache() {
    let (_dir, ctx, _) = macos_cache_tree();
    let sneaky = ctx
        .macos_container_data()
        .join("Library")
        .join("Caches")
        .join("MSG9.db");
    write_sized(&sneaky, 8);
    let report = scan(&ctx, &aged_config()).unwrap();
    let item = report
        .items
        .iter()
        .find(|item| item.path.ends_with("MSG9.db"))
        .expect("database in cache");
    assert_eq!(item.disposition, ItemDisposition::KeepProtected);
}

#[test]
fn wechat_named_custom_cache_outside_default_roots_can_be_cleaned() {
    let dir = TempDir::new().unwrap();
    let mut ctx = DiscoveryContext::macos_fixture(dir.path());
    fs::create_dir_all(ctx.macos_container_data()).unwrap();
    let custom = dir.path().join("portable-WeChat-cache");
    write_sized(&custom.join("blob.bin"), 16);
    ctx.custom_paths = vec![custom.clone()];
    let mut config = aged_config();
    config.custom_paths = ctx.custom_paths.clone();

    apply(&ctx, &config, false).unwrap();
    assert!(!custom.join("blob.bin").exists());
}
