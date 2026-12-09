use super::ecdsa_ssh_signature::EcdsaSshSignature;
use crate::SshSignature;
use crate::protocol::codec::{SshAgentCodecError, SshReader, SshWriter};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WebAuthnEcdsaSshSignature<const COMPONENT_BYTES: usize> {
    signature: EcdsaSshSignature<COMPONENT_BYTES>,
    flags: u8,
    counter: u32,
    origin: String,
    client_data: Vec<u8>,
    extensions: Vec<u8>,
}

pub type WebAuthnEcdsaP256SshSignature = WebAuthnEcdsaSshSignature<32>;

impl<const COMPONENT_BYTES: usize> WebAuthnEcdsaSshSignature<COMPONENT_BYTES> {
    pub fn new(
        signature: EcdsaSshSignature<COMPONENT_BYTES>,
        flags: u8,
        counter: u32,
        origin: String,
        client_data: Vec<u8>,
        extensions: Vec<u8>,
    ) -> Self {
        Self {
            signature,
            flags,
            counter,
            origin,
            client_data,
            extensions,
        }
    }

    pub fn signature(&self) -> &EcdsaSshSignature<COMPONENT_BYTES> {
        &self.signature
    }

    pub fn flags(&self) -> u8 {
        self.flags
    }

    pub fn counter(&self) -> u32 {
        self.counter
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn client_data(&self) -> &[u8] {
        &self.client_data
    }

    pub fn extensions(&self) -> &[u8] {
        &self.extensions
    }

    pub fn from_bytes(encoded: &[u8]) -> Result<Self, SshAgentCodecError> {
        let mut reader = SshReader::new(encoded);
        let ecdsa = reader
            .read_string()
            .map_err(|_| SshAgentCodecError::Truncated {
                field: "ECDSA signature",
            })?;
        let signature = EcdsaSshSignature::<COMPONENT_BYTES>::from_bytes(ecdsa)?;
        let flags = reader
            .read_u8()
            .map_err(|_| SshAgentCodecError::Truncated {
                field: "signature flags",
            })?;
        let counter = reader
            .read_u32()
            .map_err(|_| SshAgentCodecError::Truncated {
                field: "signature counter",
            })?;
        let origin = reader
            .read_string()
            .map_err(|_| SshAgentCodecError::Truncated {
                field: "signature origin",
            })?;
        let origin = std::str::from_utf8(origin)
            .map_err(|_| SshAgentCodecError::InvalidUtf8 {
                field: "signature origin",
            })?
            .to_owned();
        let client_data = reader
            .read_string()
            .map_err(|_| SshAgentCodecError::Truncated {
                field: "signature client data",
            })?
            .to_vec();
        let extensions = reader
            .read_string()
            .map_err(|_| SshAgentCodecError::Truncated {
                field: "signature extensions",
            })?
            .to_vec();
        if !reader.remaining().is_empty() {
            return Err(SshAgentCodecError::TrailingData {
                trailing_bytes: reader.remaining().len(),
            });
        }
        Ok(Self {
            signature,
            flags,
            counter,
            origin,
            client_data,
            extensions,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut writer = SshWriter::new();
        writer.write_string(&self.signature.to_bytes());
        writer.write_u8(self.flags);
        writer.write_u32(self.counter);
        writer.write_string(self.origin.as_bytes());
        writer.write_string(&self.client_data);
        writer.write_string(&self.extensions);
        writer.into_bytes()
    }
}

impl WebAuthnEcdsaP256SshSignature {
    pub fn into_signature(self) -> SshSignature {
        SshSignature::WebAuthnSkEcdsa(self)
    }
}
