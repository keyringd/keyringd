use crate::model::roaming_key::RoamingKey;
use crate::model::{
    Profile, ProfileId,
    device_key::{DeviceKey, DevicePrivateKeyHandle, DevicePublicKey, LocalAuthentication},
    roaming_key::{CredentialId, Passkey},
};
use keyringd_ssh_agent_protocol::SshCertificateFields;
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;
use keyringd_ssh_agent_protocol::{
    EcdsaP256SshSignature, SshCertificateBody, SshCertificateType, SshSignature,
};

/// Direct model data only: no application, service, persistence, or clock access.
pub(crate) struct ModelProfileFixture {
    pub format: SshSignatureAlgorithm,
    pub authentication: LocalAuthentication,
    pub key_seed: u8,
    pub valid_after: u64,
    pub valid_before: u64,
}

impl Default for ModelProfileFixture {
    fn default() -> Self {
        Self {
            format: SshSignatureAlgorithm::EcdsaSha2NistP256,
            authentication: LocalAuthentication::NotRequired,
            key_seed: 11,
            valid_after: 100,
            valid_before: 200,
        }
    }
}

impl ModelProfileFixture {
    pub(crate) fn p256_public_key(seed: u8) -> Vec<u8> {
        p256::ecdsa::SigningKey::from_slice(&[seed; 32])
            .unwrap()
            .verifying_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec()
    }

    pub(crate) fn p384_public_key(seed: u8) -> Vec<u8> {
        p384::ecdsa::SigningKey::from_slice(&[seed; 48])
            .unwrap()
            .verifying_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec()
    }

    pub(crate) fn roaming_key(format: SshSignatureAlgorithm) -> Passkey {
        let public_key = if matches!(
            format,
            SshSignatureAlgorithm::SkEcdsaSha2NistP384
                | SshSignatureAlgorithm::WebAuthnSkEcdsaSha2NistP384
        ) {
            Self::p384_public_key(7)
        } else {
            Self::p256_public_key(7)
        };
        Passkey::new(
            format.clone(),
            CredentialId::new(vec![1, 2]),
            vec![7; 32],
            public_key,
        )
        .unwrap()
    }

    pub(crate) fn build(&self) -> Profile {
        let roaming_key = Self::roaming_key(SshSignatureAlgorithm::SkEcdsaSha2NistP256);
        let device_public_key = if self.format == SshSignatureAlgorithm::EcdsaSha2NistP384 {
            DevicePublicKey::from_ecdsa_p384(&Self::p384_public_key(self.key_seed)).unwrap()
        } else {
            DevicePublicKey::from_ecdsa_p256(&Self::p256_public_key(self.key_seed)).unwrap()
        };
        let public_key = device_public_key
            .to_ssh_public_key(self.format.is_sk_ecdsa().then_some(Passkey::RP_ID))
            .unwrap();
        let certificate = SshCertificateBody::from_public_key(
            vec![1; 32],
            public_key,
            SshCertificateFields {
                serial: 1,
                certificate_type: SshCertificateType::User,
                key_id: b"model-test".to_vec(),
                valid_principals: vec![b"principal".to_vec()],
                valid_after: self.valid_after,
                valid_before: self.valid_before,
                critical_options: vec![],
                extensions: vec![],
                reserved: vec![],
                signature_key: roaming_key.to_ssh_public_key(),
            },
        )
        .prepare()
        .unwrap()
        // Signature validity is outside these model tests.
        .with_signature(SshSignature::Ecdsa(EcdsaP256SshSignature::new(
            [1; 32], [2; 32],
        )));
        Profile::new(
            ProfileId::from_stored("model-profile".into()),
            "Work".into(),
            true,
            DeviceKey::new(
                DevicePrivateKeyHandle::new(vec![3]),
                certificate,
                self.authentication,
                self.format.clone(),
            )
            .unwrap(),
            RoamingKey::Passkey(roaming_key),
        )
        .unwrap()
    }
}
