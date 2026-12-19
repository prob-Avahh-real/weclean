use serde::{Deserialize, Serialize};

/// 可清理的缓存分类。聊天数据库与用户文件不属于任何可清理分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum CacheCategory {
    MiniProgram,
    Cache,
    Logs,
    Temp,
    Custom,
}

impl CacheCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MiniProgram => "mini_program",
            Self::Cache => "cache",
            Self::Logs => "logs",
            Self::Temp => "temp",
            Self::Custom => "custom",
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::MiniProgram => "小程序缓存",
            Self::Cache => "系统缓存",
            Self::Logs => "日志",
            Self::Temp => "临时文件",
            Self::Custom => "自定义路径",
        }
    }

    pub fn all() -> [Self; 5] {
        [
            Self::MiniProgram,
            Self::Cache,
            Self::Logs,
            Self::Temp,
            Self::Custom,
        ]
    }
}

impl std::fmt::Display for CacheCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label_zh())
    }
}
