use keyringd_ssh_agent_protocol::{
    EcdsaSshSignature, SshPublicKey, SshSignature, SshSignatureAlgorithm,
};
use p256::ecdsa::signature::Verifier;

/// Public information only. A slot is a locator, never proof of key identity.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PivKey {
    slot: u8,
    signature_algorithm: SshSignatureAlgorithm,
    #[serde(serialize_with = "crate::util::base64url_serde::serialize")]
    public_key: Vec<u8>,
}

impl<'de> serde::Deserialize<'de> for PivKey {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            slot: u8,
            signature_algorithm: SshSignatureAlgorithm,
            #[serde(deserialize_with = "crate::util::base64url_serde::deserialize")]
            public_key: Vec<u8>,
        }
        let f = Fields::deserialize(deserializer)?;
        let key = Self::new(f.slot, f.public_key).map_err(serde::de::Error::custom)?;
        if f.signature_algorithm != key.signature_algorithm {
            return Err(serde::de::Error::custom(
                "PIV algorithm and public key disagree",
            ));
        }
        Ok(key)
    }
}
impl PivKey {
    pub const RETIRED_SLOTS: std::ops::RangeInclusive<u8> = 0x82..=0x95;

    pub fn new(slot: u8, public_key: Vec<u8>) -> Result<Self, &'static str> {
        if !Self::RETIRED_SLOTS.contains(&slot) {
            return Err("expected a retired PIV slot");
        }
        let signature_algorithm = match public_key.len() {
            65 if p256::PublicKey::from_sec1_bytes(&public_key).is_ok() => {
                SshSignatureAlgorithm::EcdsaSha2NistP256
            }
            97 if p384::PublicKey::from_sec1_bytes(&public_key).is_ok() => {
                SshSignatureAlgorithm::EcdsaSha2NistP384
            }
            _ => return Err("invalid uncompressed PIV public key"),
        };
        Ok(Self {
            slot,
            signature_algorithm,
            public_key,
        })
    }

    pub fn fingerprint(&self) -> String {
        use base64::Engine;
        use sha2::{Digest, Sha256};
        base64::engine::general_purpose::STANDARD_NO_PAD
            .encode(Sha256::digest(self.to_ssh_public_key().to_bytes()))
    }
    pub fn slot(&self) -> u8 {
        self.slot
    }
    pub fn public_key(&self) -> &[u8] {
        &self.public_key
    }
    pub fn signature_algorithm(&self) -> SshSignatureAlgorithm {
        self.signature_algorithm.clone()
    }
    pub fn to_ssh_public_key(&self) -> SshPublicKey {
        match self.signature_algorithm {
            SshSignatureAlgorithm::EcdsaSha2NistP256 => {
                SshPublicKey::from_ecdsa_p256_pubkey(&self.public_key)
            }
            _ => SshPublicKey::from_ecdsa_p384_pubkey(&self.public_key),
        }
        .expect("validated PIV key")
    }

    pub fn verify(&self, message: &[u8], der: &[u8]) -> Result<SshSignature, ecdsa::Error> {
        match self.signature_algorithm {
            SshSignatureAlgorithm::EcdsaSha2NistP256 => {
                let sig = p256::ecdsa::Signature::from_der(der)?;
                p256::ecdsa::VerifyingKey::from_sec1_bytes(&self.public_key)?
                    .verify(message, &sig)?;
                let (r, s) = sig.split_bytes();
                Ok(EcdsaSshSignature::<32>::new(r, s).into_signature())
            }
            _ => {
                let sig = p384::ecdsa::Signature::from_der(der)?;
                p384::ecdsa::VerifyingKey::from_sec1_bytes(&self.public_key)?
                    .verify(message, &sig)?;
                let (r, s) = sig.split_bytes();
                Ok(EcdsaSshSignature::<48>::new(r, s).into_signature())
            }
        }
    }
}
