use thiserror::Error;

#[derive(Debug, Error)]
pub enum CommonError {
    #[error("unknown {kind} value: {value:?}")]
    UnknownVariant { kind: &'static str, value: String },
    #[error("user has no credential set")]
    MissingCredential,
    #[error("invalid value: {0}")]
    Invalid(String),
}
