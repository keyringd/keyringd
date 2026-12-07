use super::SshCertificateFields;
use crate::protocol::codec::SshWriter;
use crate::{EcdsaPublicKey, SshAgentCodecError, SshEllipticCurve, SshKeyAlgorithm};

/// The fields of an ordinary OpenSSH ECDSA certificate preceding its CA signature.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EcdsaCertificateBody {
    pub nonce: Vec<u8>,
    pub curve: SshEllipticCurve,
    pub q: Vec<u8>,
    pub fields: SshCertificateFields,
}

impl EcdsaCertificateBody {
    pub(super) fn algorithm(&self) -> SshKeyAlgorithm {
        match self.curve {
            SshEllipticCurve::NistP256 => SshKeyAlgorithm::EcdsaSha2NistP256Certificate,
            SshEllipticCurve::NistP384 => SshKeyAlgorithm::EcdsaSha2NistP384Certificate,
        }
    }

    pub(super) fn validate(&self) -> Result<(), SshAgentCodecError> {
        EcdsaPublicKey::new(self.curve, &self.q)?;
        self.fields.validate()
    }

    pub(super) fn encode(&self, writer: &mut SshWriter) {
        writer.write_string(self.algorithm().as_bytes());
        writer.write_string(&self.nonce);
        writer.write_string(self.curve.as_bytes());
        writer.write_string(&self.q);
        self.fields.encode(writer);
    }
}
