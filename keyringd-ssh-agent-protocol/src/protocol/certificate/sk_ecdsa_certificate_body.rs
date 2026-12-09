use super::SshCertificateFields;
use crate::protocol::codec::SshWriter;
use crate::{
    EcdsaPublicKey, SkEcdsaPublicKey, SshAgentCodecError, SshEllipticCurve, SshKeyAlgorithm,
    SshPublicKey,
};

/// The fields of an OpenSSH SK-ECDSA certificate preceding its CA signature.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkEcdsaCertificateBody {
    pub nonce: Vec<u8>,
    curve: SshEllipticCurve,
    pub q: Vec<u8>,
    pub application: Vec<u8>,
    pub fields: SshCertificateFields,
}

impl SkEcdsaCertificateBody {
    pub(super) fn new(
        nonce: Vec<u8>,
        curve: SshEllipticCurve,
        q: Vec<u8>,
        application: Vec<u8>,
        fields: SshCertificateFields,
    ) -> Self {
        Self {
            nonce,
            curve,
            q,
            application,
            fields,
        }
    }

    pub fn curve(&self) -> SshEllipticCurve {
        self.curve
    }

    pub(super) fn algorithm(&self) -> SshKeyAlgorithm {
        SshKeyAlgorithm::sk_ecdsa_certificate(self.curve)
            .expect("validated SK certificate has a supported SSH algorithm")
    }

    pub(super) fn validate(&self) -> Result<(), SshAgentCodecError> {
        if SshKeyAlgorithm::sk_ecdsa_certificate(self.curve).is_none() {
            return Err(SshAgentCodecError::Unsupported {
                field: "SK-ECDSA certificate curve",
            });
        }
        EcdsaPublicKey::new(self.curve, &self.q)?;
        self.fields.validate()
    }

    pub(super) fn public_key(&self) -> Result<SshPublicKey, SshAgentCodecError> {
        SkEcdsaPublicKey::new(self.curve, &self.q, self.application.clone())
            .map(SshPublicKey::SkEcdsa)
    }

    pub(super) fn encode(&self, writer: &mut SshWriter) {
        writer.write_string(self.algorithm().as_bytes());
        writer.write_string(&self.nonce);
        writer.write_string(self.curve.as_bytes());
        writer.write_string(&self.q);
        writer.write_string(&self.application);
        self.fields.encode(writer);
    }
}
