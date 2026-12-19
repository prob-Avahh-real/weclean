use std::path::{Component, Path};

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

/// 判断路径是否过宽，禁止把用户主目录或系统文档根目录当作清理目标。
pub fn is_overbroad_root(path: &Path, home: &Path, documents: &Path) -> bool {
    let path = crate::platform::normalize(path);
    let home = crate::platform::normalize(home);
    let documents = crate::platform::normalize(documents);
    path == home || path == documents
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
    if lower.ends_with(".db-wal") || lower.ends_with(".db-shm") || lower.ends_with(".sqlite-wal") {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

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
        assert!(is_protected_dir_name("Msg"));
        assert!(is_protected_dir_name("FileStorage"));
    }

    #[test]
    fn allows_plain_cache_files() {
        assert!(!is_protected_path(&PathBuf::from(
            "/tmp/.wxapplet/Applet/wx1234567890abcdef/usr/cache.bin"
        )));
        assert!(!is_protected_file_name("cache.bin"));
    }
}
