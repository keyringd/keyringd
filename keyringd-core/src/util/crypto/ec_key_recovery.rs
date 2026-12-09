use ecdsa::RecoveryId;
use keyringd_ssh_agent_protocol::SshEllipticCurve;
use sha2::{Digest, Sha256, Sha384};

use super::RecoveryError;

/// Curve-specific primitives used by the shared two-assertion recovery flow.
trait EcKeyRecoveryCurve {
    type Signature;
    type VerifyingKey;

    const RECOVERY_ID_COUNT: u8;

    fn prehash(data: &[u8]) -> Vec<u8>;
    fn signature_from_der(bytes: &[u8]) -> Result<Self::Signature, ecdsa::Error>;
    fn recover(
        prehash: &[u8],
        signature: &Self::Signature,
        id: RecoveryId,
    ) -> Option<Self::VerifyingKey>;
    fn public_key_from_sec1(bytes: &[u8]) -> Result<Self::VerifyingKey, ecdsa::Error>;
    fn public_key_to_sec1(key: &Self::VerifyingKey) -> Vec<u8>;
    fn verifies(prehash: &[u8], signature: &Self::Signature, key: &Self::VerifyingKey) -> bool;
}

impl EcKeyRecoveryCurve for p256::NistP256 {
    type Signature = p256::ecdsa::Signature;
    type VerifyingKey = p256::ecdsa::VerifyingKey;

    const RECOVERY_ID_COUNT: u8 = 2;

    fn prehash(data: &[u8]) -> Vec<u8> {
        Sha256::digest(data).to_vec()
    }

    fn signature_from_der(bytes: &[u8]) -> Result<Self::Signature, ecdsa::Error> {
        Self::Signature::from_der(bytes)
    }

    fn recover(
        prehash: &[u8],
        signature: &Self::Signature,
        id: RecoveryId,
    ) -> Option<Self::VerifyingKey> {
        Self::VerifyingKey::recover_from_prehash(prehash, signature, id).ok()
    }

    fn public_key_from_sec1(bytes: &[u8]) -> Result<Self::VerifyingKey, ecdsa::Error> {
        Self::VerifyingKey::from_sec1_bytes(bytes)
    }

    fn public_key_to_sec1(key: &Self::VerifyingKey) -> Vec<u8> {
        key.to_sec1_point(false).as_bytes().to_vec()
    }

    fn verifies(prehash: &[u8], signature: &Self::Signature, key: &Self::VerifyingKey) -> bool {
        ecdsa::signature::hazmat::PrehashVerifier::verify_prehash(key, prehash, signature).is_ok()
    }
}

impl EcKeyRecoveryCurve for p384::NistP384 {
    type Signature = p384::ecdsa::Signature;
    type VerifyingKey = p384::ecdsa::VerifyingKey;

    const RECOVERY_ID_COUNT: u8 = 4;

    fn prehash(data: &[u8]) -> Vec<u8> {
        Sha384::digest(data).to_vec()
    }

    fn signature_from_der(bytes: &[u8]) -> Result<Self::Signature, ecdsa::Error> {
        Self::Signature::from_der(bytes)
    }

    fn recover(
        prehash: &[u8],
        signature: &Self::Signature,
        id: RecoveryId,
    ) -> Option<Self::VerifyingKey> {
        Self::VerifyingKey::recover_from_prehash(prehash, signature, id).ok()
    }

    fn public_key_from_sec1(bytes: &[u8]) -> Result<Self::VerifyingKey, ecdsa::Error> {
        Self::VerifyingKey::from_sec1_bytes(bytes)
    }

    fn public_key_to_sec1(key: &Self::VerifyingKey) -> Vec<u8> {
        key.to_sec1_point(false).as_bytes().to_vec()
    }

    fn verifies(prehash: &[u8], signature: &Self::Signature, key: &Self::VerifyingKey) -> bool {
        ecdsa::signature::hazmat::PrehashVerifier::verify_prehash(key, prehash, signature).is_ok()
    }
}

pub(crate) fn candidates(
    curve: SshEllipticCurve,
    signed_data: &[u8],
    signature_der: &[u8],
) -> Result<Vec<Vec<u8>>, RecoveryError> {
    match curve {
        SshEllipticCurve::NistP256 => candidates_for::<p256::NistP256>(signed_data, signature_der),
        SshEllipticCurve::NistP384 => candidates_for::<p384::NistP384>(signed_data, signature_der),
    }
}

pub(crate) fn identify(
    curve: SshEllipticCurve,
    candidates: &[Vec<u8>],
    signed_data: &[u8],
    signature_der: &[u8],
) -> Result<Vec<u8>, RecoveryError> {
    match curve {
        SshEllipticCurve::NistP256 => {
            identify_for::<p256::NistP256>(candidates, signed_data, signature_der)
        }
        SshEllipticCurve::NistP384 => {
            identify_for::<p384::NistP384>(candidates, signed_data, signature_der)
        }
    }
}

fn candidates_for<C: EcKeyRecoveryCurve>(
    signed_data: &[u8],
    signature_der: &[u8],
) -> Result<Vec<Vec<u8>>, RecoveryError> {
    let prehash = C::prehash(signed_data);
    let signature =
        C::signature_from_der(signature_der).map_err(RecoveryError::InvalidSignature)?;

    let mut result = Vec::new();
    for id in 0..C::RECOVERY_ID_COUNT {
        let recovery_id = RecoveryId::try_from(id)
            .map_err(|error| RecoveryError::RecoveryFailed(Some(error.into())))?;
        if let Some(key) = C::recover(&prehash, &signature, recovery_id) {
            result.push(C::public_key_to_sec1(&key));
        }
    }
    if result.is_empty() {
        return Err(RecoveryError::RecoveryFailed(None));
    }
    Ok(result)
}

fn identify_for<C: EcKeyRecoveryCurve>(
    candidates: &[Vec<u8>],
    signed_data: &[u8],
    signature_der: &[u8],
) -> Result<Vec<u8>, RecoveryError> {
    let prehash = C::prehash(signed_data);
    let signature =
        C::signature_from_der(signature_der).map_err(RecoveryError::InvalidSignature)?;

    for candidate in candidates {
        let key = C::public_key_from_sec1(candidate)
            .map_err(|error| RecoveryError::RecoveryFailed(Some(error.into())))?;
        if C::verifies(&prehash, &signature, &key) {
            return Ok(candidate.clone());
        }
    }
    Err(RecoveryError::AmbiguousRecovery)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecdsa::signature::hazmat::PrehashSigner;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::VerifyingKey;
    use p256::elliptic_curve::Generate;

    fn sign(signing_key: &SigningKey, signed_data: &[u8]) -> Vec<u8> {
        let digest = Sha256::digest(signed_data);
        let (signature, _) = signing_key.sign_prehash(&digest).unwrap();
        signature.to_der().to_bytes().to_vec()
    }

    keyringd_testkit::scenario! {
        group "identify" {
            case "Identifies the original public key using a second signature" {
                given "a P-256 key pair and the expected uncompressed SEC1 public key" {
                    let signing_key = SigningKey::generate();
                    let verifying_key = VerifyingKey::from(&signing_key);
                    let expected = verifying_key.to_sec1_point(false).as_bytes().to_vec();
                }
                when "public-key candidates are recovered from a signature over the first message" {
                    let sig1 = sign(&signing_key, b"message1");
                    let cands = candidates(SshEllipticCurve::NistP256, b"message1", &sig1).unwrap();
                }
                then "Two public key candidates are restored" {
                    assert!(cands.len() == 2);
                }
                when "the candidates are checked against a signature over a different message" {
                    let sig2 = sign(&signing_key, b"message2");
                    let identified = identify(SshEllipticCurve::NistP256, &cands, b"message2", &sig2).unwrap();
                }
                then "the candidate that produced both signatures is returned as the original public key" {
                    assert_eq!(identified, expected);
                }
            }
        }
        group "candidates" {
            case "Recovers both possible P-256 public keys from one signature" {
                given "a P-256 signature over a known message" {
                    let signing_key = SigningKey::generate();
                    let sig = sign(&signing_key, b"test");
                }
                when "public-key recovery is attempted without a second signature" {
                    let cands = candidates(SshEllipticCurve::NistP256, b"test", &sig).unwrap();
                }
                then "both mathematically valid public-key candidates are returned" {
                    assert_eq!(cands.len(), 2);
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "P-384 key recovery" {
            case "Recovers the P-384 public key from two assertions" {
                verify "the second SHA-384 ECDSA signature identifies the correct recovery candidate" {
                    let signing_key = p384::ecdsa::SigningKey::from_slice(&[3; 48]).unwrap();
                    let expected = signing_key.verifying_key().to_sec1_point(false).as_bytes().to_vec();
                    let sign_p384 = |message: &[u8]| {
                        let (signature, _): (p384::ecdsa::Signature, _) = signing_key
                            .sign_prehash(&Sha384::digest(message)).unwrap();
                        signature.to_der().to_bytes().to_vec()
                    };
                    let candidates = candidates(SshEllipticCurve::NistP384, b"first", &sign_p384(b"first")).unwrap();
                    assert!(candidates.len() >= 2);
                    assert_eq!(identify(SshEllipticCurve::NistP384, &candidates, b"second", &sign_p384(b"second")).unwrap(), expected);
                }
            }
        }
    }
}
