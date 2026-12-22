use crate::PivKeyAlgorithm;

/// A decoded PIV signature. Verify it against the expected public key and message before use.
#[derive(Debug)]
pub enum PivSignature {
    EcdsaP256(p256::ecdsa::Signature),
    EcdsaP384(p384::ecdsa::Signature),
}

impl PivSignature {
    pub fn from_der(algorithm: PivKeyAlgorithm, der: &[u8]) -> Result<Self, ecdsa::Error> {
        match algorithm {
            PivKeyAlgorithm::EccP256 => p256::ecdsa::Signature::from_der(der).map(Self::EcdsaP256),
            PivKeyAlgorithm::EccP384 => p384::ecdsa::Signature::from_der(der).map(Self::EcdsaP384),
        }
    }
}
