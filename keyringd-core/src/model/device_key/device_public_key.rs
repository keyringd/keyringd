use super::DeviceKeyAlgorithm;
use keyringd_ssh_agent_protocol::{
    EcdsaPublicKey, SshAgentCodecError, SshEllipticCurve, SshPublicKey,
};

#[derive(Clone, Debug)]
pub struct DevicePublicKey(EcdsaPublicKey);

impl DevicePublicKey {
    pub fn from_ecdsa_p256(q: &[u8]) -> Result<Self, SshAgentCodecError> {
        EcdsaPublicKey::new(SshEllipticCurve::NistP256, q).map(Self)
    }

    pub fn from_ecdsa_p384(q: &[u8]) -> Result<Self, SshAgentCodecError> {
        EcdsaPublicKey::new(SshEllipticCurve::NistP384, q).map(Self)
    }

    /// `Some(application)` produces an SK key; `None` produces an ordinary key.
    pub(crate) fn to_ssh_public_key(
        &self,
        application: Option<&str>,
    ) -> Result<SshPublicKey, SshAgentCodecError> {
        match (self.0.curve(), application) {
            (_, None) => Ok(SshPublicKey::Ecdsa(self.0.clone())),
            (SshEllipticCurve::NistP256, Some(application)) => {
                SshPublicKey::from_sk_ecdsa_p256_pubkey(self.0.q(), application)
            }
            (SshEllipticCurve::NistP384, Some(_)) => Err(SshAgentCodecError::Unsupported {
                field: "P-384 security key algorithm",
            }),
        }
    }

    pub fn algorithm(&self) -> DeviceKeyAlgorithm {
        match self.0.curve() {
            SshEllipticCurve::NistP256 => DeviceKeyAlgorithm::EcdsaP256,
            SshEllipticCurve::NistP384 => DeviceKeyAlgorithm::EcdsaP384,
        }
    }

    pub fn public_key_bytes(&self) -> &[u8] {
        self.0.q()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::ModelProfileFixture;
    use keyringd_ssh_agent_protocol::SshKeyAlgorithm;

    keyringd_testkit::scenario! {
        group "DevicePublicKey::to_ssh_public_key" {
            case "Encodes ordinary keys or security keys with the supplied application" {
                verify "an application selects SK encoding and is preserved exactly" {
                    let bytes = ModelProfileFixture::p256_public_key(11);
                    let key = DevicePublicKey::from_ecdsa_p256(&bytes).unwrap();
                    let plain = key.to_ssh_public_key(None).unwrap();
                    assert_eq!(
                        plain.algorithm(),
                        SshKeyAlgorithm::EcdsaSha2NistP256
                    );
                    assert_eq!(plain, SshPublicKey::from_ecdsa_p256_pubkey(&bytes).unwrap());
                    for application in ["ssh:keyringd", "ssh:other"] {
                        let blob = key.to_ssh_public_key(Some(application)).unwrap();
                        assert_eq!(
                            blob.algorithm(),
                            SshKeyAlgorithm::SkEcdsaSha2NistP256
                        );
                        assert_eq!(
                            blob,
                            SshPublicKey::from_sk_ecdsa_p256_pubkey(&bytes, application).unwrap()
                        );
                    }
                }
            }
            case "Rejects invalid P-256 points at construction" {
                verify "an invalid point cannot enter the typed key model" {
                    for bytes in [vec![], vec![0], vec![3; 65]] {
                        assert!(DevicePublicKey::from_ecdsa_p256(&bytes).is_err());
                    }
                }
            }
        }
        group "DevicePublicKey accessors" {
            case "Derives the algorithm from the variant and preserves the public key bytes" {
                verify "the variant determines the algorithm and the payload retains Q" {
                    let bytes = ModelProfileFixture::p256_public_key(11);
                    let key = DevicePublicKey::from_ecdsa_p256(&bytes).unwrap();
                    assert!(matches!(key.algorithm(), DeviceKeyAlgorithm::EcdsaP256));
                    assert_eq!(key.public_key_bytes(), bytes);
                }
            }
        }
    }
}
