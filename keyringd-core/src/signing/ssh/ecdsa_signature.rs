use keyringd_ssh_agent_protocol::{EcdsaP256SshSignature, EcdsaP384SshSignature, SshEllipticCurve};

use super::ecdsa_signature_error::EcdsaSignatureError;

/// Validated ECDSA scalars ready for the selected SSH signature encoding.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(crate) struct EcdsaSignature {
    curve: SshEllipticCurve,
    bytes: Vec<u8>,
}

impl EcdsaSignature {
    pub(crate) fn from_raw(
        curve: SshEllipticCurve,
        bytes: &[u8],
    ) -> Result<Self, EcdsaSignatureError> {
        let scalar_len = scalar_len(curve);
        if bytes.len() != scalar_len * 2 {
            return Err(EcdsaSignatureError::RawLength {
                expected: scalar_len * 2,
                actual: bytes.len(),
            });
        }
        let bytes = match curve {
            SshEllipticCurve::NistP256 => p256::ecdsa::Signature::from_slice(bytes)
                .map_err(EcdsaSignatureError::RawScalars)?
                .to_bytes()
                .to_vec(),
            SshEllipticCurve::NistP384 => p384::ecdsa::Signature::from_slice(bytes)
                .map_err(EcdsaSignatureError::RawScalars)?
                .to_bytes()
                .to_vec(),
        };
        Ok(Self { curve, bytes })
    }

    pub(crate) fn from_der(
        curve: SshEllipticCurve,
        bytes: &[u8],
    ) -> Result<Self, EcdsaSignatureError> {
        let raw = match curve {
            SshEllipticCurve::NistP256 => p256::ecdsa::Signature::from_der(bytes)
                .map_err(EcdsaSignatureError::Der)?
                .to_bytes()
                .to_vec(),
            SshEllipticCurve::NistP384 => p384::ecdsa::Signature::from_der(bytes)
                .map_err(EcdsaSignatureError::Der)?
                .to_bytes()
                .to_vec(),
        };
        Ok(Self { curve, bytes: raw })
    }

    pub(crate) fn to_p256_ssh_signature(&self) -> EcdsaP256SshSignature {
        assert_eq!(self.curve, SshEllipticCurve::NistP256);
        EcdsaP256SshSignature::new(self.r(), self.s())
    }

    pub(crate) fn to_p384_ssh_signature(&self) -> EcdsaP384SshSignature {
        assert_eq!(self.curve, SshEllipticCurve::NistP384);
        EcdsaP384SshSignature::new(self.r(), self.s())
    }

    pub(crate) fn r(&self) -> &[u8] {
        &self.bytes[..scalar_len(self.curve)]
    }

    pub(crate) fn s(&self) -> &[u8] {
        &self.bytes[scalar_len(self.curve)..]
    }
}

fn scalar_len(curve: SshEllipticCurve) -> usize {
    match curve {
        SshEllipticCurve::NistP256 => 32,
        SshEllipticCurve::NistP384 => 48,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_and_der_preserve_scalars_for_both_curves() {
        for (curve, width) in [
            (SshEllipticCurve::NistP256, 32),
            (SshEllipticCurve::NistP384, 48),
        ] {
            let mut raw = vec![1; width * 2];
            raw[width..].fill(2);
            let der = match curve {
                SshEllipticCurve::NistP256 => p256::ecdsa::Signature::from_slice(&raw)
                    .unwrap()
                    .to_der()
                    .as_bytes()
                    .to_vec(),
                SshEllipticCurve::NistP384 => p384::ecdsa::Signature::from_slice(&raw)
                    .unwrap()
                    .to_der()
                    .as_bytes()
                    .to_vec(),
            };
            let decoded = EcdsaSignature::from_raw(curve, &raw).unwrap();
            assert_eq!(EcdsaSignature::from_der(curve, &der).unwrap(), decoded);
            match curve {
                SshEllipticCurve::NistP256 => {
                    let ssh = decoded.to_p256_ssh_signature();
                    assert_eq!(ssh.r(), vec![1; width]);
                    assert_eq!(ssh.s(), vec![2; width]);
                }
                SshEllipticCurve::NistP384 => {
                    let ssh = decoded.to_p384_ssh_signature();
                    assert_eq!(ssh.r(), vec![1; width]);
                    assert_eq!(ssh.s(), vec![2; width]);
                }
            }
            assert!(matches!(
                EcdsaSignature::from_raw(curve, &raw[..raw.len() - 1]),
                Err(EcdsaSignatureError::RawLength { expected, actual })
                    if expected == raw.len() && actual == raw.len() - 1
            ));
        }
    }

    #[test]
    fn malformed_signatures_are_rejected_for_both_curves() {
        for (curve, width) in [
            (SshEllipticCurve::NistP256, 32),
            (SshEllipticCurve::NistP384, 48),
        ] {
            for length in [0, 1, width * 2 - 1, width * 2 + 1] {
                assert!(matches!(
                    EcdsaSignature::from_raw(curve, &vec![1; length]),
                    Err(EcdsaSignatureError::RawLength { expected, actual })
                        if expected == width * 2 && actual == length
                ));
            }
            let mut zero_r = vec![1; width * 2];
            zero_r[..width].fill(0);
            let mut zero_s = vec![1; width * 2];
            zero_s[width..].fill(0);
            for raw in [vec![0; width * 2], vec![0xff; width * 2], zero_r, zero_s] {
                assert!(matches!(
                    EcdsaSignature::from_raw(curve, &raw),
                    Err(EcdsaSignatureError::RawScalars(_))
                ));
            }
            for der in [
                &[][..],
                &[0x30, 0x01, 0],
                &[0x30, 0x06, 0x02, 0x01, 0, 0x02, 0x01, 1],
                &[0x30, 0x06, 0x02, 0x01, 1, 0x02, 0x01, 0],
            ] {
                assert!(matches!(
                    EcdsaSignature::from_der(curve, der),
                    Err(EcdsaSignatureError::Der(_))
                ));
            }
        }
    }
}
