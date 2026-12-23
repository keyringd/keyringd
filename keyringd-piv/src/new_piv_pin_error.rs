#[derive(Clone, Copy, Debug, thiserror::Error)]
pub enum NewPivPinError {
    #[error("invalid PIN or PUK format")]
    InvalidFormat,
    #[error("factory PIN or PUK")]
    FactoryDefault,
}
