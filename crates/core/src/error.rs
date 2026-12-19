use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON 错误: {0}")]
    Json(#[from] serde_json::Error),

    #[error("路径不在允许的清理范围内: {0}")]
    PathEscape(PathBuf),

    #[error("受保护路径，拒绝删除: {0}")]
    Protected(PathBuf),

    #[error("未满足清理阈值: {0}")]
    ThresholdNotMet(String),

    #[error("移入回收站失败: {0}")]
    Trash(String),

    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;
