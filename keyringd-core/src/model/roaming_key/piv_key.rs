use keyringd_piv::{PivKeyAlgorithm, PivPublicKey, PivSignature};
use keyringd_ssh_agent_protocol::{
    EcdsaSshSignature, SshPublicKey, SshSignature, SshSignatureAlgorithm,
};

/// Profile representation of a PIV public key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PivKey(PivPublicKey);

impl From<PivPublicKey> for PivKey {
    fn from(key: PivPublicKey) -> Self {
        Self(key)
    }
}

impl serde::Serialize for PivKey {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(serde::Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Fields<'a> {
            signature_algorithm: SshSignatureAlgorithm,
            #[serde(serialize_with = "crate::util::base64url_serde::serialize")]
            public_key: &'a [u8],
        }
        Fields {
            signature_algorithm: self.signature_algorithm(),
            public_key: self.public_key(),
        }
        .serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for PivKey {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Fields {
            signature_algorithm: SshSignatureAlgorithm,
            #[serde(deserialize_with = "crate::util::base64url_serde::deserialize")]
            public_key: Vec<u8>,
        }
        let f = Fields::deserialize(deserializer)?;
        let key = Self::new(f.public_key).map_err(serde::de::Error::custom)?;
        if f.signature_algorithm != key.signature_algorithm() {
            return Err(serde::de::Error::custom(
                "PIV algorithm and public key disagree",
            ));
        }
        Ok(key)
    }
}
impl PivKey {
    pub fn new(public_key: Vec<u8>) -> Result<Self, &'static str> {
        PivPublicKey::new(public_key).map(Self)
    }
    pub fn public_key(&self) -> &[u8] {
        self.0.as_bytes()
    }
    pub(crate) fn piv_public_key(&self) -> &PivPublicKey {
        &self.0
    }
    pub fn algorithm(&self) -> PivKeyAlgorithm {
        self.0.algorithm()
    }
    pub fn signature_algorithm(&self) -> SshSignatureAlgorithm {
        match self.algorithm() {
            PivKeyAlgorithm::EccP256 => SshSignatureAlgorithm::EcdsaSha2NistP256,
            PivKeyAlgorithm::EccP384 => SshSignatureAlgorithm::EcdsaSha2NistP384,
        }
    }
    pub fn to_ssh_public_key(&self) -> SshPublicKey {
        match self.algorithm() {
            PivKeyAlgorithm::EccP256 => SshPublicKey::from_ecdsa_p256_pubkey(self.public_key()),
            PivKeyAlgorithm::EccP384 => SshPublicKey::from_ecdsa_p384_pubkey(self.public_key()),
        }
        .expect("validated PIV key")
    }

    pub(crate) fn verify_and_encode(
        &self,
        message: &[u8],
        signature: &PivSignature,
    ) -> Result<SshSignature, ecdsa::Error> {
        self.0.verify(message, signature)?;
        match signature {
            PivSignature::EcdsaP256(sig) => {
                let (r, s) = sig.split_bytes();
                Ok(EcdsaSshSignature::<32>::new(r, s).into_signature())
            }
            PivSignature::EcdsaP384(sig) => {
                let (r, s) = sig.split_bytes();
                Ok(EcdsaSshSignature::<48>::new(r, s).into_signature())
            }
        }
    }
}
