use std::path::{Path, PathBuf};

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
            data_dir: home.join("Library").join("Application Support").join("WeClean"),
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

/// 将路径规范化为绝对路径；失败时退回原路径。
pub fn normalize(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        }
    })
}

pub fn is_within(path: &Path, root: &Path) -> bool {
    let path = normalize(path);
    let root = normalize(root);
    path.starts_with(&root)
}
