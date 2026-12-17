use yubikit::piv::{HashAlgorithm, KeyType};

#[derive(Clone, Copy, Debug)]
pub enum PivCurve {
    P256,
    P384,
}
impl PivCurve {
    pub(crate) fn parameters(self) -> (KeyType, HashAlgorithm) {
        match self {
            Self::P256 => (KeyType::EccP256, HashAlgorithm::Sha256),
            Self::P384 => (KeyType::EccP384, HashAlgorithm::Sha384),
        }
    }
}
