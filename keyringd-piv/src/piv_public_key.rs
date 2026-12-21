use crate::{PivKeyAlgorithm, PivSignature};
use p256::ecdsa::signature::Verifier;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PivPublicKey {
    algorithm: PivKeyAlgorithm,
    public_key: Vec<u8>,
}

impl PivPublicKey {
    pub fn new(public_key: Vec<u8>) -> Result<Self, &'static str> {
        let algorithm = match public_key.len() {
            65 if p256::PublicKey::from_sec1_bytes(&public_key).is_ok() => PivKeyAlgorithm::EccP256,
            97 if p384::PublicKey::from_sec1_bytes(&public_key).is_ok() => PivKeyAlgorithm::EccP384,
            _ => return Err("invalid uncompressed PIV public key"),
        };
        Ok(Self {
            algorithm,
            public_key,
        })
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.public_key
    }
    pub fn algorithm(&self) -> PivKeyAlgorithm {
        self.algorithm
    }
    pub fn verify(&self, message: &[u8], der: &[u8]) -> Result<PivSignature, ecdsa::Error> {
        match self.algorithm {
            PivKeyAlgorithm::EccP256 => {
                let sig = p256::ecdsa::Signature::from_der(der)?;
                p256::ecdsa::VerifyingKey::from_sec1_bytes(&self.public_key)?
                    .verify(message, &sig)?;
                Ok(PivSignature::EcdsaP256(sig))
            }
            PivKeyAlgorithm::EccP384 => {
                let sig = p384::ecdsa::Signature::from_der(der)?;
                p384::ecdsa::VerifyingKey::from_sec1_bytes(&self.public_key)?
                    .verify(message, &sig)?;
                Ok(PivSignature::EcdsaP384(sig))
            }
        }
    }
}
