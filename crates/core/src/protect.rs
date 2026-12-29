use std::path::{Component, Path, PathBuf};

use crate::platform::{
    is_real_dir, is_real_file, is_symlink, is_within, lexical_absolute, paths_equal,
    DiscoveryContext,
};

/// 硬编码、不可被配置覆盖的受保护目录名（大小写不敏感）。
/// 这些目录存放聊天记录、账号凭据、配置或用户保存的文件。
pub const PROTECTED_DIR_NAMES: &[&str] = &[
    "msg",
    "db_storage",
    "filestorage",
    "file_storage",
    "config",
    "login",
    "all users",
    "all_users",
    "backup",
    "sqlite",
    "head_imgs",
    "keyvalue",
    "mmappedkv",
    "newmmappedkv",
    "preferences",
];

const PROTECTED_EXTENSIONS: &[&str] = &[
    "db", "sqlite", "sqlite3", "exe", "dll", "dylib", "so", "msi", "sys", "ocx",
];

const SQLITE_SIDECAR_SUFFIXES: &[&str] = &[
    ".db-wal",
    ".db-shm",
    ".db-journal",
    ".sqlite-wal",
    ".sqlite-shm",
    ".sqlite-journal",
    ".sqlite3-wal",
    ".sqlite3-shm",
    ".sqlite3-journal",
];

const HOME_FORBIDDEN_NAMES: &[&str] = &[
    "desktop",
    "downloads",
    "documents",
    "pictures",
    "music",
    "movies",
    "videos",
    "public",
    "library",
    "appdata",
    "applications",
    ".ssh",
    ".gnupg",
    ".aws",
    ".docker",
    ".kube",
    ".config",
    ".local",
    ".mozilla",
];

const WECHAT_PATH_MARKERS: &[&str] = &[
    "wechat",
    "xwechat",
    "wxapplet",
    "tencent",
    "xinwechat",
    "wechat files",
    "wechatappex",
];

/// 判断路径是否过宽，禁止把用户主目录或系统文档根目录当作清理目标。
pub fn is_overbroad_root(path: &Path, home: &Path, documents: &Path) -> bool {
    if is_filesystem_root(path) {
        return true;
    }
    if paths_equal(path, home) || paths_equal(path, documents) {
        return true;
    }
    if is_within(home, path) || is_within(documents, path) {
        return true;
    }
    if let (Some(path), Some(home)) = (lexical_absolute(path), lexical_absolute(home)) {
        if path
            .parent()
            .is_some_and(|parent| paths_equal(parent, &home))
        {
            if let Some(name) = path.file_name() {
                let lower = name.to_string_lossy().to_ascii_lowercase();
                if HOME_FORBIDDEN_NAMES.iter().any(|item| *item == lower) {
                    return true;
                }
            }
        }
    }
    false
}

pub fn is_forbidden_custom_root(path: &Path, ctx: &DiscoveryContext) -> bool {
    if is_overbroad_root(path, &ctx.home, &ctx.documents) {
        return true;
    }
    if paths_equal(path, &ctx.appdata)
        || paths_equal(path, &ctx.local_appdata)
        || paths_equal(path, &ctx.data_dir)
        || is_within(&ctx.data_dir, path)
    {
        return true;
    }
    if is_within(path, &ctx.data_dir) {
        return true;
    }
    false
}

pub fn looks_like_wechat_path(path: &Path) -> bool {
    path.components().any(|component| {
        if let Component::Normal(name) = component {
            let lower = name.to_string_lossy().to_ascii_lowercase();
            WECHAT_PATH_MARKERS
                .iter()
                .any(|marker| lower.contains(marker))
        } else {
            false
        }
    })
}

/// 校验自定义清理路径。相对路径、符号链接、过宽根目录与受保护位置一律拒绝。
pub fn validate_custom_path(
    path: &Path,
    ctx: &DiscoveryContext,
    allowed_roots: &[PathBuf],
) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err("自定义路径必须是绝对路径".into());
    }
    if is_symlink(path) {
        return Err("拒绝将符号链接作为自定义清理路径".into());
    }
    if !(is_real_dir(path) || is_real_file(path)) {
        return Err("自定义路径不存在或不是普通文件/目录".into());
    }

    let canonical = crate::platform::normalize(path);

    if is_protected_path(&canonical) || is_protected_path(path) {
        return Err("自定义路径指向受保护的聊天数据、账号或数据库文件".into());
    }
    if is_forbidden_custom_root(&canonical, ctx) {
        return Err("自定义路径过宽，或指向主目录、文档、桌面等敏感位置".into());
    }

    let inside_discovered_root = allowed_roots
        .iter()
        .any(|root| is_within(&canonical, root) || paths_equal(&canonical, root));
    if !inside_discovered_root && !looks_like_wechat_path(&canonical) {
        return Err("自定义路径必须位于已发现的微信目录内，或路径本身可识别为微信数据目录".into());
    }

    Ok(canonical)
}

/// 判断路径是否受零丢失保护。即使自定义路径指向这些位置，也绝不会删除。
pub fn is_protected_path(path: &Path) -> bool {
    for component in path.components() {
        if let Component::Normal(name) = component {
            if is_protected_dir_name(&name.to_string_lossy()) {
                return true;
            }
            if is_protected_file_name(&name.to_string_lossy()) {
                return true;
            }
        }
    }
    false
}

pub fn is_protected_dir_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    PROTECTED_DIR_NAMES.iter().any(|item| *item == lower)
}

pub fn is_protected_file_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("msg") && (lower.ends_with(".db") || lower.contains(".db-")) {
        return true;
    }
    if SQLITE_SIDECAR_SUFFIXES
        .iter()
        .any(|suffix| lower.ends_with(suffix))
    {
        return true;
    }
    if let Some(ext) = Path::new(&lower).extension().and_then(|e| e.to_str()) {
        if PROTECTED_EXTENSIONS.contains(&ext) {
            return true;
        }
    }
    false
}

/// 目录遍历时遇到受保护目录应立即停止向下。
pub fn should_skip_dir(path: &Path) -> bool {
    path.file_name()
        .map(|name| is_protected_dir_name(&name.to_string_lossy()))
        .unwrap_or(false)
        || is_protected_path(path)
}

fn is_filesystem_root(path: &Path) -> bool {
    let normalized = crate::platform::normalize(path);
    normalized.parent().is_none()
        || normalized
            .components()
            .filter(|component| matches!(component, Component::Normal(_)))
            .count()
            == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::DiscoveryContext;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn protects_chat_databases_and_msg_dirs() {
        assert!(is_protected_path(&PathBuf::from(
            "/tmp/WeChat Files/wxid_demo/Msg/MSG0.db"
        )));
        assert!(is_protected_path(&PathBuf::from(
            "/tmp/xwechat_files/acct/db_storage/message/message_0.db"
        )));
        assert!(is_protected_path(&PathBuf::from("/cache/foo.sqlite")));
        assert!(is_protected_file_name("MSG12.db"));
        assert!(is_protected_file_name("MSG12.db-journal"));
        assert!(is_protected_file_name("foo.sqlite-shm"));
        assert!(is_protected_dir_name("Msg"));
        assert!(is_protected_dir_name("FileStorage"));
        assert!(is_protected_dir_name("FILESTORAGE"));
    }

    #[test]
    fn allows_plain_cache_files() {
        assert!(!is_protected_path(&PathBuf::from(
            "/tmp/.wxapplet/Applet/wx1234567890abcdef/usr/cache.bin"
        )));
        assert!(!is_protected_file_name("cache.bin"));
    }

    #[test]
    fn rejects_home_desktop_and_relative_custom_paths() {
        let dir = tempdir().unwrap();
        let ctx = DiscoveryContext::macos_fixture(dir.path());
        fs::create_dir_all(dir.path().join("Desktop")).unwrap();
        fs::create_dir_all(ctx.macos_container_data()).unwrap();

        assert!(is_overbroad_root(dir.path(), &ctx.home, &ctx.documents));
        assert!(is_overbroad_root(
            &dir.path().join("Desktop"),
            &ctx.home,
            &ctx.documents
        ));
        assert!(validate_custom_path(Path::new("."), &ctx, &[]).is_err());
        assert!(validate_custom_path(&dir.path().join("Desktop"), &ctx, &[]).is_err());
    }
}
