//! Единые типы ошибок ядра с сообщениями для UI на русском языке.

use thiserror::Error;

pub type Result<T> = std::result::Result<T, GudiniError>;

#[derive(Debug, Error)]
pub enum GudiniError {
    #[error("Ошибка ввода-вывода: {0}")]
    Io(#[from] std::io::Error),

    #[error("Ошибка формата данных: {0}")]
    Format(String),

    #[error("Ошибка JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Ошибка Windows DPAPI: {0}")]
    Dpapi(String),

    #[error("Некорректный адрес или ссылка: {0}")]
    InvalidUri(String),

    #[error("Ошибка запуска ядра: {0}")]
    CoreLaunch(String),

    #[error("Ошибка сети: {0}")]
    Network(String),

    #[error("Недостаточно прав доступа: {0}")]
    AccessDenied(String),
}
