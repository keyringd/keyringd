use super::{
    EcdsaCertificateBody, SkEcdsaCertificateBody, SshCertificateFields,
    SshCertificateSigningRequest,
};
use crate::protocol::codec::SshWriter;
use crate::{EcdsaPublicKey, SshAgentCodecError, SshKeyAlgorithm, SshPublicKey};

/// Algorithm-specific certificate fields covered by the CA signature.
/// Subject fields are inline wire fields, never another public key blob.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SshCertificateBody {
    Ecdsa(EcdsaCertificateBody),
    SkEcdsa(SkEcdsaCertificateBody),
}

impl SshCertificateBody {
    /// Build the certificate's inline subject fields from a standalone public key.
    ///
    /// A certificate blob cannot be passed as the subject:
    /// ```compile_fail
    /// use keyringd_ssh_agent_protocol::{SshCertificate, SshCertificateBody, SshCertificateFields};
    /// fn nested(certificate: SshCertificate, fields: SshCertificateFields) {
    ///     SshCertificateBody::from_public_key(vec![], certificate.to_key_blob(), fields);
    /// }
    /// ```
    pub fn from_public_key(
        nonce: Vec<u8>,
        key: SshPublicKey,
        fields: SshCertificateFields,
    ) -> Self {
        match key {
            SshPublicKey::Ecdsa(key) => Self::Ecdsa(EcdsaCertificateBody {
                nonce,
                curve: key.curve(),
                q: key.q().to_vec(),
                fields,
            }),
            SshPublicKey::SkEcdsa(key) => Self::SkEcdsa(SkEcdsaCertificateBody::new(
                nonce,
                key.curve(),
                key.q().to_vec(),
                key.application().to_vec(),
                fields,
            )),
        }
    }

    pub fn prepare(self) -> Result<SshCertificateSigningRequest, SshAgentCodecError> {
        self.validate()?;
        let signing_bytes = self.encode();
        Ok(SshCertificateSigningRequest::new(self, signing_bytes))
    }

    pub fn nonce(&self) -> &[u8] {
        match self {
            Self::Ecdsa(body) => &body.nonce,
            Self::SkEcdsa(body) => &body.nonce,
        }
    }

    pub fn fields(&self) -> &SshCertificateFields {
        match self {
            Self::Ecdsa(body) => &body.fields,
            Self::SkEcdsa(body) => &body.fields,
        }
    }

    pub fn fields_mut(&mut self) -> &mut SshCertificateFields {
        match self {
            Self::Ecdsa(body) => &mut body.fields,
            Self::SkEcdsa(body) => &mut body.fields,
        }
    }

    /// Construct a standalone public key from the inline subject fields.
    pub fn public_key(&self) -> Result<SshPublicKey, SshAgentCodecError> {
        match self {
            Self::Ecdsa(body) => EcdsaPublicKey::new(body.curve, &body.q).map(SshPublicKey::Ecdsa),
            Self::SkEcdsa(body) => body.public_key(),
        }
    }

    pub fn algorithm(&self) -> SshKeyAlgorithm {
        match self {
            Self::Ecdsa(body) => body.algorithm(),
            Self::SkEcdsa(body) => body.algorithm(),
        }
    }

    pub(super) fn validate(&self) -> Result<(), SshAgentCodecError> {
        match self {
            Self::Ecdsa(body) => body.validate(),
            Self::SkEcdsa(body) => body.validate(),
        }
    }

    pub(super) fn encode(&self) -> Vec<u8> {
        let mut writer = SshWriter::new();
        match self {
            Self::Ecdsa(body) => body.encode(&mut writer),
            Self::SkEcdsa(body) => body.encode(&mut writer),
        }
        writer.into_bytes()
    }
}
