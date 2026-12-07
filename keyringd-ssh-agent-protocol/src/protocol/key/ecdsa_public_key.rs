use super::SshEllipticCurve;
use crate::SshAgentCodecError;

/// A validated ECDSA public point, retaining its original SEC1 encoding.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EcdsaPublicKey {
    curve: SshEllipticCurve,
    q: Vec<u8>,
}

impl EcdsaPublicKey {
    pub fn new(curve: SshEllipticCurve, q: &[u8]) -> Result<Self, SshAgentCodecError> {
        let valid = match curve {
            SshEllipticCurve::NistP256 => p256::PublicKey::from_sec1_bytes(q).is_ok(),
            SshEllipticCurve::NistP384 => p384::PublicKey::from_sec1_bytes(q).is_ok(),
        };
        if !valid {
            return Err(SshAgentCodecError::InvalidValue {
                field: "public key",
                reason: match curve {
                    SshEllipticCurve::NistP256 => "not a valid ECDSA P-256 point",
                    SshEllipticCurve::NistP384 => "not a valid ECDSA P-384 point",
                },
            });
        }
        Ok(Self {
            curve,
            q: q.to_vec(),
        })
    }

    pub fn curve(&self) -> SshEllipticCurve {
        self.curve
    }

    pub fn q(&self) -> &[u8] {
        &self.q
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::elliptic_curve::sec1::ToSec1Point;

    #[test]
    fn validates_point_against_selected_curve() {
        let p256 = p256::SecretKey::from_slice(&[1; 32])
            .unwrap()
            .public_key()
            .to_sec1_point(false);
        let p384 = p384::SecretKey::from_slice(&[1; 48])
            .unwrap()
            .public_key()
            .to_sec1_point(false);

        assert!(EcdsaPublicKey::new(SshEllipticCurve::NistP256, p256.as_bytes()).is_ok());
        assert!(EcdsaPublicKey::new(SshEllipticCurve::NistP384, p384.as_bytes()).is_ok());
        assert!(EcdsaPublicKey::new(SshEllipticCurve::NistP256, p384.as_bytes()).is_err());
        assert!(EcdsaPublicKey::new(SshEllipticCurve::NistP384, p256.as_bytes()).is_err());
    }
}
