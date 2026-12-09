use super::{EcdsaPublicKey, SshEllipticCurve, SshKeyAlgorithm};
use crate::SshAgentCodecError;

/// The curve, Q, and application fields of an SSH SK-ECDSA public key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkEcdsaPublicKey {
    key: EcdsaPublicKey,
    application: Vec<u8>,
}

impl SkEcdsaPublicKey {
    pub fn new(
        curve: SshEllipticCurve,
        q: &[u8],
        application: impl Into<Vec<u8>>,
    ) -> Result<Self, SshAgentCodecError> {
        if SshKeyAlgorithm::sk_ecdsa_public_key(curve).is_none() {
            return Err(SshAgentCodecError::Unsupported {
                field: "SK-ECDSA public key curve",
            });
        }
        Ok(Self {
            key: EcdsaPublicKey::new(curve, q)?,
            application: application.into(),
        })
    }

    pub fn curve(&self) -> SshEllipticCurve {
        self.key.curve()
    }

    pub fn q(&self) -> &[u8] {
        self.key.q()
    }

    pub fn application(&self) -> &[u8] {
        &self.application
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p384::elliptic_curve::sec1::ToSec1Point;

    #[test]
    fn accepts_p384_when_its_sk_algorithm_is_supported() {
        let q = p384::SecretKey::from_slice(&[1; 48])
            .unwrap()
            .public_key()
            .to_sec1_point(false);
        let key = SkEcdsaPublicKey::new(SshEllipticCurve::NistP384, q.as_bytes(), b"ssh:").unwrap();
        assert_eq!(key.curve(), SshEllipticCurve::NistP384);
        assert_eq!(key.q(), q.as_bytes());
        assert_eq!(key.application(), b"ssh:");
    }
}
