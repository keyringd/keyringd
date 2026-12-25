use sha2::{Digest, Sha256, Sha384};
use yubikit::piv::{HashAlgorithm, KeyType};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PivKeyAlgorithm {
    #[default]
    EccP256,
    EccP384,
}

impl PivKeyAlgorithm {
    pub(crate) fn key_type(self) -> KeyType {
        match self {
            Self::EccP256 => KeyType::EccP256,
            Self::EccP384 => KeyType::EccP384,
        }
    }

    pub(super) fn supports(key_type: KeyType) -> bool {
        matches!(key_type, KeyType::EccP256 | KeyType::EccP384)
    }

    pub(super) fn hash_algorithm(self) -> HashAlgorithm {
        match self {
            Self::EccP256 => HashAlgorithm::Sha256,
            Self::EccP384 => HashAlgorithm::Sha384,
        }
    }

    pub(crate) fn digest(self, message: &[u8]) -> Vec<u8> {
        match self {
            Self::EccP256 => Sha256::digest(message).to_vec(),
            Self::EccP384 => Sha384::digest(message).to_vec(),
        }
    }
}
