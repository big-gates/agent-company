use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApplicationErrorKind {
    Validation,
    Forbidden,
    NotFound,
    Internal,
}

impl ApplicationErrorKind {
    pub(crate) const fn error_code(self) -> &'static str {
        match self {
            Self::Validation => "VALIDATION_ERROR",
            Self::Forbidden => "FORBIDDEN",
            Self::NotFound => "NOT_FOUND",
            Self::Internal => "INTERNAL_ERROR",
        }
    }
}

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

impl ApplicationError {
    pub(crate) const fn kind(&self) -> ApplicationErrorKind {
        match self {
            Self::Validation(_) => ApplicationErrorKind::Validation,
            Self::Forbidden(_) => ApplicationErrorKind::Forbidden,
            Self::NotFound(_) => ApplicationErrorKind::NotFound,
            Self::Io(_) | Self::Serialization(_) | Self::External(_) | Self::Runtime(_) => {
                ApplicationErrorKind::Internal
            }
        }
    }

    pub(crate) const fn error_code(&self) -> &'static str {
        self.kind().error_code()
    }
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

#[cfg(test)]
mod tests {
    use super::{ApplicationError, ApplicationErrorKind};

    #[test]
    fn application_error_codes_are_canonical_across_variants() {
        let cases = [
            (
                ApplicationError::Validation("invalid".to_string()),
                ApplicationErrorKind::Validation,
                "VALIDATION_ERROR",
            ),
            (
                ApplicationError::Forbidden("forbidden".to_string()),
                ApplicationErrorKind::Forbidden,
                "FORBIDDEN",
            ),
            (
                ApplicationError::NotFound("missing".to_string()),
                ApplicationErrorKind::NotFound,
                "NOT_FOUND",
            ),
            (
                ApplicationError::Io("io".to_string()),
                ApplicationErrorKind::Internal,
                "INTERNAL_ERROR",
            ),
            (
                ApplicationError::Serialization("serde".to_string()),
                ApplicationErrorKind::Internal,
                "INTERNAL_ERROR",
            ),
            (
                ApplicationError::External("ext".to_string()),
                ApplicationErrorKind::Internal,
                "INTERNAL_ERROR",
            ),
            (
                ApplicationError::Runtime("runtime".to_string()),
                ApplicationErrorKind::Internal,
                "INTERNAL_ERROR",
            ),
        ];

        for (error, expected_kind, expected_code) in cases {
            assert_eq!(error.kind(), expected_kind);
            assert_eq!(error.error_code(), expected_code);
        }
    }
}
