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
    pub fn verify(&self, message: &[u8], signature: &PivSignature) -> Result<(), ecdsa::Error> {
        match (self.algorithm, signature) {
            (PivKeyAlgorithm::EccP256, PivSignature::EcdsaP256(sig)) => {
                p256::ecdsa::VerifyingKey::from_sec1_bytes(&self.public_key)?.verify(message, sig)
            }
            (PivKeyAlgorithm::EccP384, PivSignature::EcdsaP384(sig)) => {
                p384::ecdsa::VerifyingKey::from_sec1_bytes(&self.public_key)?.verify(message, sig)
            }
            _ => Err(ecdsa::Error::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Signer;

    keyringd_testkit::scenario! {
        group "PIV signature verification" {
            case "Decoding does not establish validity" {
                verify "reject malformed DER, a changed message and a mismatched curve" {
                    let signing_key = p256::ecdsa::SigningKey::from_slice(&[1; 32]).unwrap();
                    let key = PivPublicKey::new(signing_key.verifying_key().to_sec1_point(false).as_bytes().to_vec()).unwrap();
                    let signature: p256::ecdsa::Signature = signing_key.sign(b"message");
                    let der = signature.to_der();
                    assert!(PivSignature::from_der(key.algorithm(), &[0]).is_err());
                    let decoded = PivSignature::from_der(key.algorithm(), der.as_bytes()).unwrap();
                    key.verify(b"message", &decoded).unwrap();
                    assert!(key.verify(b"changed", &decoded).is_err());
                    let other = PivSignature::from_der(PivKeyAlgorithm::EccP384, der.as_bytes()).unwrap();
                    assert!(key.verify(b"message", &other).is_err());
                }
            }
        }
    }
}
