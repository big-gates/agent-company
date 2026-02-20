use thiserror::Error;

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("지원하지 않는 단계입니다: {0}")]
    UnsupportedStage(String),
}
