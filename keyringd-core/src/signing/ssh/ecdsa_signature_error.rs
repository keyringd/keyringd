#[derive(Debug, thiserror::Error)]
pub(crate) enum EcdsaSignatureError {
    #[error("raw ECDSA signature must contain {expected} bytes, got {actual}")]
    RawLength { expected: usize, actual: usize },
    #[error("invalid raw ECDSA signature")]
    RawScalars(#[source] ecdsa::Error),
    #[error("invalid DER-encoded ECDSA signature")]
    Der(#[source] ecdsa::Error),
}
