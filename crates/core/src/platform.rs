use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 发现逻辑使用的宿主平台。测试可强制指定 macOS / Windows 布局。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostPlatform {
    Macos,
    Windows,
    Other,
}

impl HostPlatform {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Macos
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Other
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Macos => "macos",
            Self::Windows => "windows",
            Self::Other => "other",
        }
    }
}

/// 路径发现上下文。生产环境从系统目录读取，测试可指向临时目录。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryContext {
    pub platform: HostPlatform,
    pub home: PathBuf,
    pub documents: PathBuf,
    pub appdata: PathBuf,
    pub local_appdata: PathBuf,
    pub data_dir: PathBuf,
    pub custom_paths: Vec<PathBuf>,
}

impl DiscoveryContext {
    pub fn from_system() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let documents = dirs::document_dir().unwrap_or_else(|| home.join("Documents"));
        let appdata = dirs::config_dir().unwrap_or_else(|| home.join("AppData").join("Roaming"));
        let local_appdata =
            dirs::data_local_dir().unwrap_or_else(|| home.join("AppData").join("Local"));
        let data_dir = dirs::data_dir()
            .unwrap_or_else(|| home.join(".local").join("share"))
            .join("WeClean");

        Self {
            platform: HostPlatform::current(),
            home,
            documents,
            appdata,
            local_appdata,
            data_dir,
            custom_paths: Vec::new(),
        }
    }

    pub fn macos_fixture(home: impl Into<PathBuf>) -> Self {
        let home = home.into();
        Self {
            platform: HostPlatform::Macos,
            documents: home.join("Documents"),
            appdata: home.join("Library").join("Application Support"),
            local_appdata: home.join("Library").join("Caches"),
            data_dir: home
                .join("Library")
                .join("Application Support")
                .join("WeClean"),
            custom_paths: Vec::new(),
            home,
        }
    }

    pub fn windows_fixture(home: impl Into<PathBuf>) -> Self {
        let home = home.into();
        Self {
            platform: HostPlatform::Windows,
            documents: home.join("Documents"),
            appdata: home.join("AppData").join("Roaming"),
            local_appdata: home.join("AppData").join("Local"),
            data_dir: home.join("AppData").join("Roaming").join("WeClean"),
            custom_paths: Vec::new(),
            home,
        }
    }

    pub fn with_custom_paths(mut self, paths: Vec<PathBuf>) -> Self {
        self.custom_paths = paths;
        self
    }

    pub fn config_path(&self) -> PathBuf {
        self.data_dir.join("config.json")
    }

    pub fn history_path(&self) -> PathBuf {
        self.data_dir.join("history.json")
    }

    pub fn macos_container_data(&self) -> PathBuf {
        self.home
            .join("Library")
            .join("Containers")
            .join("com.tencent.xinWeChat")
            .join("Data")
    }
}

/// 将路径规范化为绝对路径；失败时退回词法绝对路径。
pub fn normalize(path: &Path) -> PathBuf {
    canonicalize_existing(path)
        .or_else(|| lexical_absolute(path))
        .unwrap_or_else(|| path.to_path_buf())
}

/// 判断 `path` 是否位于 `root` 之内（含自身）。
///
/// 同时检查词法路径与真实路径：`..` 不能靠 `starts_with` 混过去，
/// 根目录本身若是符号链接则直接拒绝，避免把遍历带出允许范围。
pub fn is_within(path: &Path, root: &Path) -> bool {
    if is_symlink(root) {
        return false;
    }

    let Some(path_lex) = lexical_absolute(path) else {
        return false;
    };
    let Some(root_lex) = lexical_absolute(root) else {
        return false;
    };
    if !path_starts_with(&path_lex, &root_lex) {
        return false;
    }

    match (real_path_nofollow_leaf(path), canonicalize_existing(root)) {
        (Some(path_real), Some(root_real)) => path_starts_with(&path_real, &root_real),
        (None, Some(root_real)) => {
            // 目标已消失时，至少要求其仍存在的祖先解析后仍落在根内。
            match existing_ancestor(path).and_then(|ancestor| canonicalize_existing(&ancestor)) {
                Some(ancestor_real) => path_starts_with(&ancestor_real, &root_real),
                None => true,
            }
        }
        _ => true,
    }
}

pub fn paths_equal(left: &Path, right: &Path) -> bool {
    let left = normalize(left);
    let right = normalize(right);
    path_starts_with(&left, &right) && path_starts_with(&right, &left)
}

pub fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false)
}

pub fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|meta| meta.is_dir() && !meta.file_type().is_symlink())
        .unwrap_or(false)
}

pub fn is_real_file(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|meta| meta.is_file() && !meta.file_type().is_symlink())
        .unwrap_or(false)
}

pub fn lexical_absolute(path: &Path) -> Option<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };

    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            Component::Normal(name) => out.push(name),
        }
    }
    Some(strip_verbatim_prefix(out))
}

fn canonicalize_existing(path: &Path) -> Option<PathBuf> {
    fs::canonicalize(path).ok().map(strip_verbatim_prefix)
}

fn real_path_nofollow_leaf(path: &Path) -> Option<PathBuf> {
    let lexical = lexical_absolute(path)?;
    if is_symlink(&lexical) {
        let parent = lexical.parent()?;
        let name = lexical.file_name()?;
        let mut real = canonicalize_existing(parent)?;
        real.push(name);
        return Some(real);
    }
    canonicalize_existing(&lexical).or(Some(lexical))
}

fn existing_ancestor(path: &Path) -> Option<PathBuf> {
    let mut current = lexical_absolute(path)?;
    loop {
        if current.exists() {
            return Some(current);
        }
        if !current.pop() {
            return None;
        }
    }
}

fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path
    }
}

fn path_starts_with(path: &Path, root: &Path) -> bool {
    let mut path_comps = path.components();
    for root_comp in root.components() {
        match path_comps.next() {
            Some(path_comp) if components_equal(path_comp, root_comp) => {}
            _ => return false,
        }
    }
    true
}

fn components_equal(left: Component<'_>, right: Component<'_>) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        left.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&right.as_os_str().to_string_lossy())
    } else {
        left == right
    }
}

pub fn has_symlink_between(path: &Path, root: &Path) -> bool {
    let Some(mut current) = lexical_absolute(path) else {
        return true;
    };
    let Some(root) = lexical_absolute(root) else {
        return true;
    };

    loop {
        if is_symlink(&current) {
            return true;
        }
        if paths_equal(&current, &root) {
            return false;
        }
        if !current.pop() {
            return true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn parent_components_cannot_hide_inside_prefix() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("wechat");
        fs::create_dir_all(root.join("cache")).unwrap();
        let escaped = root.join("cache").join("..").join("..").join("outside.txt");
        assert!(!is_within(&escaped, &root));
    }

    #[test]
    fn lexical_resolution_stays_inside_root() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("wechat");
        let file = root.join("cache").join("a.bin");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, b"x").unwrap();
        let dotted = root.join("cache").join(".").join("a.bin");
        assert!(is_within(&dotted, &root));
        assert!(is_within(&file, &root));
    }

    #[cfg(unix)]
    #[test]
    fn symlink_root_is_never_within() {
        let dir = tempdir().unwrap();
        let real = dir.path().join("real");
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("a.bin"), b"x").unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(!is_within(&link.join("a.bin"), &link));
    }
}
