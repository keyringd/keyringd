use keyringd_fido::webauthn::{CoseAlgorithmIdentifier, CredentialPublicKey};
use keyringd_ssh_agent_protocol::{SshEllipticCurve, SshPublicKey};
use p256::elliptic_curve::sec1::ToSec1Point;

use super::{PasskeyAttestationResponseError, RoamingKeyError};

/// A validated EC point with its curve preserved across attestation and signing.
pub(super) enum RoamingKeyPublicKey {
    P256(p256::PublicKey, Vec<u8>),
    P384(p384::PublicKey, Vec<u8>),
}

impl RoamingKeyPublicKey {
    pub(super) fn cose_algorithm_for_curve(
        curve: SshEllipticCurve,
    ) -> Result<CoseAlgorithmIdentifier, RoamingKeyError> {
        Ok(match curve {
            SshEllipticCurve::NistP256 => CoseAlgorithmIdentifier::ES256,
            SshEllipticCurve::NistP384 => CoseAlgorithmIdentifier::ES384,
        })
    }

    pub(super) fn from_sec1(
        curve: SshEllipticCurve,
        bytes: &[u8],
    ) -> Result<Self, RoamingKeyError> {
        match curve {
            SshEllipticCurve::NistP256 => p256::PublicKey::from_sec1_bytes(bytes)
                .map(|key| Self::P256(key, bytes.to_vec()))
                .map_err(RoamingKeyError::InvalidPublicKey),
            SshEllipticCurve::NistP384 => p384::PublicKey::from_sec1_bytes(bytes)
                .map(|key| Self::P384(key, bytes.to_vec()))
                .map_err(RoamingKeyError::InvalidPublicKey),
        }
    }

    pub(super) fn from_credential_public_key(
        key: &CredentialPublicKey,
    ) -> Result<Self, PasskeyAttestationResponseError> {
        let curve = match key.algorithm() {
            CoseAlgorithmIdentifier::ES256 => SshEllipticCurve::NistP256,
            CoseAlgorithmIdentifier::ES384 => SshEllipticCurve::NistP384,
            _ => return Err(PasskeyAttestationResponseError::Context),
        };
        let bytes = key.ecdsa_sec1_public_key()?;
        Self::from_sec1(curve, &bytes).map_err(|_| PasskeyAttestationResponseError::Context)
    }

    pub(super) fn to_sec1_bytes(&self) -> Vec<u8> {
        match self {
            Self::P256(_, bytes) | Self::P384(_, bytes) => bytes.clone(),
        }
    }

    pub(super) fn matches_sec1(&self, bytes: &[u8]) -> bool {
        match self {
            Self::P256(key, _) => {
                p256::PublicKey::from_sec1_bytes(bytes).is_ok_and(|other| other == *key)
            }
            Self::P384(key, _) => {
                p384::PublicKey::from_sec1_bytes(bytes).is_ok_and(|other| other == *key)
            }
        }
    }

    pub(super) fn verify_der_signature(
        &self,
        data: &[u8],
        signature_der: &[u8],
    ) -> Result<(), PasskeyAttestationResponseError> {
        use p256::ecdsa::signature::Verifier;
        match self {
            Self::P256(key, _) => {
                let verifier =
                    p256::ecdsa::VerifyingKey::from_sec1_bytes(key.to_sec1_point(false).as_bytes())
                        .map_err(|_| PasskeyAttestationResponseError::Signature)?;
                let signature = p256::ecdsa::Signature::from_der(signature_der)
                    .map_err(|_| PasskeyAttestationResponseError::Signature)?;
                verifier
                    .verify(data, &signature)
                    .map_err(|_| PasskeyAttestationResponseError::Signature)
            }
            Self::P384(key, _) => {
                let verifier =
                    p384::ecdsa::VerifyingKey::from_sec1_bytes(key.to_sec1_point(false).as_bytes())
                        .map_err(|_| PasskeyAttestationResponseError::Signature)?;
                let signature = p384::ecdsa::Signature::from_der(signature_der)
                    .map_err(|_| PasskeyAttestationResponseError::Signature)?;
                verifier
                    .verify(data, &signature)
                    .map_err(|_| PasskeyAttestationResponseError::Signature)
            }
        }
    }

    pub(super) fn to_ssh_public_key(&self, rp_id: &str) -> SshPublicKey {
        let (curve, bytes) = match self {
            Self::P256(_, bytes) => (SshEllipticCurve::NistP256, bytes),
            Self::P384(_, bytes) => (SshEllipticCurve::NistP384, bytes),
        };
        SshPublicKey::from_sk_ecdsa_pubkey(curve, bytes, rp_id)
            .expect("validated Passkey public key has the matching curve")
    }
}
