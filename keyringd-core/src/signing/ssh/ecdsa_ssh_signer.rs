use super::SshSigner;
use crate::application::ApplicationError;
use crate::model::EcdsaP256Signature;
use crate::model::device_key::DevicePrivateKeyHandle;
use crate::service::DeviceKeyService;
use crate::service::DeviceKeySigningRequest;
use keyringd_ssh_agent_protocol::SshSignature;
use keyringd_ssh_agent_protocol::{EcdsaP384SshSignature, SshSignatureAlgorithm};
use sha2::{Digest, Sha256, Sha384};

pub(crate) struct EcdsaSshSigner<'a, D: DeviceKeyService> {
    pub service: &'a D,
    pub context: &'a D::OperationContext,
    pub handle: &'a DevicePrivateKeyHandle,
    pub profile_name: &'a str,
    pub algorithm: SshSignatureAlgorithm,
}

impl<D: DeviceKeyService> SshSigner for EcdsaSshSigner<'_, D> {
    async fn sign(&mut self, message: &[u8]) -> Result<SshSignature, ApplicationError> {
        let digest = match self.algorithm {
            SshSignatureAlgorithm::EcdsaSha2NistP256 => Sha256::digest(message).to_vec(),
            SshSignatureAlgorithm::EcdsaSha2NistP384 => Sha384::digest(message).to_vec(),
            _ => unreachable!("ECDSA signer requires an ordinary ECDSA algorithm"),
        };
        let raw = self
            .service
            .sign(
                self.context,
                DeviceKeySigningRequest {
                    handle: self.handle,
                    profile_name: self.profile_name,
                    digest: &|_| digest.clone(),
                },
            )
            .await
            .map_err(|error| ApplicationError::from_device_key_error(self.service, error))?;
        match self.algorithm {
            SshSignatureAlgorithm::EcdsaSha2NistP256 => {
                Ok(EcdsaP256Signature::from_raw(&raw.signature)
                    .map_err(|error| ApplicationError::DeviceKey(Box::new(error)))?
                    .to_ssh_signature()
                    .into_signature())
            }
            SshSignatureAlgorithm::EcdsaSha2NistP384 => {
                let signature = p384::ecdsa::Signature::from_slice(&raw.signature)
                    .map_err(|error| ApplicationError::DeviceKey(Box::new(error)))?;
                let bytes = signature.to_bytes();
                Ok(EcdsaP384SshSignature::new(&bytes[..48], &bytes[48..]).into_signature())
            }
            _ => unreachable!("ECDSA signer requires an ordinary ECDSA algorithm"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::MockDeviceKeyService;
    use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

    keyringd_testkit::scenario! {
        group "EcdsaSshSigner::sign" {
            case "Signs sha256 digest with selected Device Key" {
                async: tokio;
                timeout: std::time::Duration::from_secs(10);
                verify "the selected key signs the SHA-256 digest" {
                    let mut service = MockDeviceKeyService::new();
                    let handle = DevicePrivateKeyHandle::new(b"selected-key".to_vec());
                    let expected_handle = handle.clone();
                    let message = b"original signing payload";
                    let expected_digest = Sha256::digest(message).to_vec();
                    service
                        .expect_sign()
                        .times(1)
                        .withf(move |_, request| {
                            request.handle.as_ref() == expected_handle.as_ref()
                                && request.profile_name == "Profile"
                                && (request.digest)(crate::model::device_key::LocalAuthentication::NotRequired).as_slice() == expected_digest
                        })
                        .returning(|_, _| {
                            let mut signature = vec![1; 32];
                            signature.extend_from_slice(&[2; 32]);
                            Ok(crate::service::DeviceKeySignature { signature, local_authentication: crate::model::device_key::LocalAuthentication::NotRequired })
                        });
                    let signature = EcdsaSshSigner {
                        service: &service,
                        context: &(),
                        handle: &handle,
                        profile_name: "Profile",
                        algorithm: SshSignatureAlgorithm::EcdsaSha2NistP256,
                    }
                    .sign(message)
                    .await
                    .unwrap();
                    assert_eq!(
                        signature.algorithm(),
                        SshSignatureAlgorithm::EcdsaSha2NistP256
                    );
                }
            }
            case "Signs a SHA-384 digest and returns an SSH P-384 signature" {
                async: tokio;
                verify "P-384 uses SHA-384 and preserves both 48-byte signature scalars" {
                    let mut service = MockDeviceKeyService::new();
                    let handle = DevicePrivateKeyHandle::new(b"p384-key".to_vec());
                    let message = b"P-384 signing payload";
                    let expected_digest = Sha384::digest(message).to_vec();
                    service.expect_sign()
                        .times(1)
                        .withf(move |_, request| (request.digest)(crate::model::device_key::LocalAuthentication::NotRequired) == expected_digest)
                        .returning(|_, _| {
                            let mut signature = vec![1; 48];
                            signature.extend_from_slice(&[2; 48]);
                            Ok(crate::service::DeviceKeySignature {
                                signature,
                                local_authentication: crate::model::device_key::LocalAuthentication::NotRequired,
                            })
                        });
                    let signature = EcdsaSshSigner {
                        service: &service,
                        context: &(),
                        handle: &handle,
                        profile_name: "Profile",
                        algorithm: SshSignatureAlgorithm::EcdsaSha2NistP384,
                    }.sign(message).await.unwrap();
                    let SshSignature::EcdsaP384(signature) = signature else {
                        panic!("expected a P-384 SSH signature")
                    };
                    assert_eq!(signature.r(), &[1; 48]);
                    assert_eq!(signature.s(), &[2; 48]);
                }
            }
        }
    }
}
