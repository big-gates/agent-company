use thiserror::Error;

#[derive(Debug, Error)]
pub enum ApplicationError {
    #[error("검증 실패: {0}")]
    Validation(String),
    #[error("권한 부족: {0}")]
    Forbidden(String),
    #[error("리소스를 찾을 수 없습니다: {0}")]
    NotFound(String),
    #[error("I/O 오류: {0}")]
    Io(String),
    #[error("직렬화 오류: {0}")]
    Serialization(String),
    #[error("외부 통신 오류: {0}")]
    External(String),
    #[error("런타임 오류: {0}")]
    Runtime(String),
}

impl From<std::io::Error> for ApplicationError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

impl From<serde_json::Error> for ApplicationError {
    fn from(value: serde_json::Error) -> Self {
        Self::Serialization(value.to_string())
    }
}

impl From<serde_yaml::Error> for ApplicationError {
    fn from(value: serde_yaml::Error) -> Self {
        Self::Serialization(value.to_string())
    }
}
