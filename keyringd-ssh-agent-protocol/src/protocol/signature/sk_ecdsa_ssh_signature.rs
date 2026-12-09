use super::ecdsa_ssh_signature::EcdsaSshSignature;
use crate::SshSignature;
use crate::protocol::codec::{SshAgentCodecError, SshReader, SshWriter};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkEcdsaSshSignature<const COMPONENT_BYTES: usize> {
    signature: EcdsaSshSignature<COMPONENT_BYTES>,
    flags: u8,
    counter: u32,
}

pub type SkEcdsaP256SshSignature = SkEcdsaSshSignature<32>;

impl<const COMPONENT_BYTES: usize> SkEcdsaSshSignature<COMPONENT_BYTES> {
    pub fn new(signature: EcdsaSshSignature<COMPONENT_BYTES>, flags: u8, counter: u32) -> Self {
        Self {
            signature,
            flags,
            counter,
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
        if !reader.remaining().is_empty() {
            return Err(SshAgentCodecError::TrailingData {
                trailing_bytes: reader.remaining().len(),
            });
        }
        Ok(Self {
            signature,
            flags,
            counter,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut writer = SshWriter::new();
        writer.write_string(&self.signature.to_bytes());
        writer.write_u8(self.flags);
        writer.write_u32(self.counter);
        writer.into_bytes()
    }
}

impl SkEcdsaP256SshSignature {
    pub fn into_signature(self) -> SshSignature {
        SshSignature::SkEcdsa(self)
    }
}
