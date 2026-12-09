use keyringd_fido::webauthn::{CoseAlgorithmIdentifier, CredentialPublicKey};
use keyringd_ssh_agent_protocol::{SshEllipticCurve, SshPublicKey};
use p256::elliptic_curve::sec1::ToSec1Point;

use super::{PasskeyAttestationResponseError, PasskeyError};

/// A validated Passkey point, retaining its original SEC1 encoding.
pub(super) struct PasskeyPublicKey {
    key: p256::PublicKey,
    bytes: Vec<u8>,
}

impl PasskeyPublicKey {
    pub(super) fn cose_algorithm_for_curve(
        curve: SshEllipticCurve,
    ) -> Result<CoseAlgorithmIdentifier, PasskeyError> {
        match curve {
            SshEllipticCurve::NistP256 => Ok(CoseAlgorithmIdentifier::ES256),
            SshEllipticCurve::NistP384 => Err(PasskeyError::UnsupportedSignatureAlgorithm),
        }
    }

    pub(super) fn from_sec1(curve: SshEllipticCurve, bytes: &[u8]) -> Result<Self, PasskeyError> {
        match curve {
            SshEllipticCurve::NistP256 => Ok(Self {
                key: p256::PublicKey::from_sec1_bytes(bytes)
                    .map_err(PasskeyError::InvalidPublicKey)?,
                bytes: bytes.to_vec(),
            }),
            SshEllipticCurve::NistP384 => Err(PasskeyError::UnsupportedSignatureAlgorithm),
        }
    }

    pub(super) fn from_credential_public_key(
        key: &CredentialPublicKey,
    ) -> Result<Self, PasskeyAttestationResponseError> {
        if key.algorithm() != CoseAlgorithmIdentifier::ES256 {
            return Err(PasskeyAttestationResponseError::Context);
        }
        let bytes = key.ecdsa_sec1_public_key()?;
        Self::from_sec1(SshEllipticCurve::NistP256, &bytes)
            .map_err(|_| PasskeyAttestationResponseError::Context)
    }

    pub(super) fn to_sec1_bytes(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    pub(super) fn matches_sec1(&self, bytes: &[u8]) -> bool {
        p256::PublicKey::from_sec1_bytes(bytes).is_ok_and(|other| other == self.key)
    }

    pub(super) fn verify_der_signature(
        &self,
        data: &[u8],
        signature_der: &[u8],
    ) -> Result<(), PasskeyAttestationResponseError> {
        use p256::ecdsa::signature::Verifier;
        let verifier =
            p256::ecdsa::VerifyingKey::from_sec1_bytes(self.key.to_sec1_point(false).as_bytes())
                .map_err(|_| PasskeyAttestationResponseError::Signature)?;
        let signature = p256::ecdsa::Signature::from_der(signature_der)
            .map_err(|_| PasskeyAttestationResponseError::Signature)?;
        verifier
            .verify(data, &signature)
            .map_err(|_| PasskeyAttestationResponseError::Signature)
    }

    pub(super) fn to_ssh_public_key(&self, rp_id: &str) -> SshPublicKey {
        SshPublicKey::from_sk_ecdsa_p256_pubkey(&self.bytes, rp_id)
            .expect("validated Passkey public key has the matching curve")
    }
}
