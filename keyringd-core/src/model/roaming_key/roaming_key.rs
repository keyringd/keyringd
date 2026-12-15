use super::{Passkey, PivKey};
use keyringd_ssh_agent_protocol::{SshPublicKey, SshSignatureAlgorithm};
use sha2::{Digest, Sha256};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum RoamingKey {
    Passkey(Passkey),
    Piv(PivKey),
}
impl RoamingKey {
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Passkey(_) => "passkey",
            Self::Piv(_) => "piv",
        }
    }
    #[cfg(test)]
    pub(crate) fn passkey(&self) -> &Passkey {
        let Self::Passkey(key) = self else {
            panic!("expected Passkey")
        };
        key
    }
    pub fn signature_algorithm(&self) -> SshSignatureAlgorithm {
        match self {
            Self::Passkey(key) => key.signature_algorithm(),
            Self::Piv(key) => key.signature_algorithm(),
        }
    }
    pub fn public_key(&self) -> &[u8] {
        match self {
            Self::Passkey(key) => key.public_key(),
            Self::Piv(key) => key.public_key(),
        }
    }
    pub fn to_ssh_public_key(&self) -> SshPublicKey {
        match self {
            Self::Passkey(key) => key.to_ssh_public_key(),
            Self::Piv(key) => key.to_ssh_public_key(),
        }
    }
    /// Derive the certificate principal from the SSH public key, including the RP ID for Passkeys.
    pub(crate) fn ssh_certificate_principal(&self) -> String {
        const PREFIX: &str = "keyringd:";
        let blob = self.to_ssh_public_key();
        let digest = Sha256::digest(blob.to_bytes());
        let mut principal = String::with_capacity(PREFIX.len() + digest.len() * 2);
        principal.push_str(PREFIX);
        for byte in digest {
            use std::fmt::Write;
            write!(&mut principal, "{byte:02x}").expect("writing to a String cannot fail");
        }
        principal
    }
}
