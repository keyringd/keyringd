use keyringd_core::model::device_key::DeviceKeyAlgorithm;
use keyringd_core::model::device_key::DevicePrivateKeyHandle;
use keyringd_core::model::device_key::DevicePublicKey;
use keyringd_core::model::device_key::LocalAuthentication;
use keyringd_core::service::DeviceKeyGenerationRequest;
use keyringd_core::service::DeviceKeyMaterial;
use keyringd_core::service::DeviceKeyProtectionChangeRequest;
use keyringd_core::service::DeviceKeyProtectionChangeResult;
use keyringd_core::service::DeviceKeyService;
use keyringd_core::service::DeviceKeySigningRequest;
use security_framework::access_control::{ProtectionMode, SecAccessControl};
use security_framework::item::{ItemSearchOptions, KeyClass, Location, Reference, SearchResult};
use security_framework::key::{Algorithm, GenerateKeyOptions, KeyType, SecKey, Token};

use super::secure_enclave_device_key_error::SecureEnclaveDeviceKeyError;

const ERR_SEC_USER_CANCELED: i32 = -128;

pub(crate) struct SecureEnclaveDeviceKeyService;

impl SecureEnclaveDeviceKeyService {
    pub(crate) fn new() -> Self {
        Self
    }

    fn generate(
        &self,
        request: DeviceKeyGenerationRequest<'_>,
    ) -> Result<DeviceKeyMaterial, SecureEnclaveDeviceKeyError> {
        let key_size = match request.algorithm {
            DeviceKeyAlgorithm::EcdsaP256 => 256,
            DeviceKeyAlgorithm::EcdsaP384 => 384,
            _ => return Err(SecureEnclaveDeviceKeyError::UnsupportedAlgorithm),
        };
        let access_flags = match request.local_authentication {
            LocalAuthentication::NotRequired => {
                security_framework::passwords::AccessControlOptions::PRIVATE_KEY_USAGE
            }
            LocalAuthentication::Required => {
                security_framework::passwords::AccessControlOptions::PRIVATE_KEY_USAGE
                    | security_framework::passwords::AccessControlOptions::USER_PRESENCE
            }
        };
        let access_control = SecAccessControl::create_with_protection(
            Some(ProtectionMode::AccessibleWhenUnlockedThisDeviceOnly),
            access_flags.bits(),
        )
        .map_err(|error| self.map_error(error))?;
        let mut options = GenerateKeyOptions::default();
        options
            .set_key_type(KeyType::ec_sec_prime_random())
            .set_size_in_bits(key_size)
            .set_label(format!("keyringd: {}", request.profile_name))
            .set_token(Token::SecureEnclave)
            .set_location(Location::DataProtectionKeychain)
            .set_access_control(access_control);
        let private_key = SecKey::new(&options).map_err(|error| {
            if error.code() == ERR_SEC_USER_CANCELED as isize {
                SecureEnclaveDeviceKeyError::UserCancelled
            } else {
                SecureEnclaveDeviceKeyError::SecurityFramework(error.into())
            }
        })?;
        let application_label = private_key
            .application_label()
            .ok_or(SecureEnclaveDeviceKeyError::KeyNotFound)?;
        let public_key = self.public_key(&private_key, request.algorithm)?;
        Ok(DeviceKeyMaterial {
            handle: DevicePrivateKeyHandle::new(application_label),
            public_key,
        })
    }

    fn find_private_key(
        &self,
        handle: &DevicePrivateKeyHandle,
    ) -> Result<SecKey, SecureEnclaveDeviceKeyError> {
        let result = ItemSearchOptions::new()
            .key_class(KeyClass::private())
            .application_label(handle.as_ref())
            .local_authentication_context(Some(
                super::authentication_context::authentication_context()?,
            ))
            .load_refs(true)
            .limit(1)
            .search()
            .map_err(|error| self.map_error(error))?
            .into_iter()
            .next()
            .ok_or(SecureEnclaveDeviceKeyError::KeyNotFound)?;
        match result {
            SearchResult::Ref(Reference::Key(key)) => Ok(key),
            _ => Err(SecureEnclaveDeviceKeyError::KeyNotFound),
        }
    }

    fn public_key(
        &self,
        private_key: &SecKey,
        algorithm: DeviceKeyAlgorithm,
    ) -> Result<DevicePublicKey, SecureEnclaveDeviceKeyError> {
        let public = private_key
            .public_key()
            .ok_or(SecureEnclaveDeviceKeyError::MissingPublicKey)?;
        let bytes = public
            .external_representation()
            .ok_or(SecureEnclaveDeviceKeyError::MissingPublicRepresentation)?
            .to_vec();
        match algorithm {
            DeviceKeyAlgorithm::EcdsaP256 => DevicePublicKey::from_ecdsa_p256(&bytes),
            DeviceKeyAlgorithm::EcdsaP384 => DevicePublicKey::from_ecdsa_p384(&bytes),
            _ => return Err(SecureEnclaveDeviceKeyError::UnsupportedAlgorithm),
        }
        .map_err(SecureEnclaveDeviceKeyError::InvalidPublicKey)
    }

    fn map_error(&self, error: security_framework::base::Error) -> SecureEnclaveDeviceKeyError {
        if error.code() == ERR_SEC_USER_CANCELED {
            SecureEnclaveDeviceKeyError::UserCancelled
        } else {
            SecureEnclaveDeviceKeyError::SecurityFramework(error.into())
        }
    }
}

impl DeviceKeyService for SecureEnclaveDeviceKeyService {
    type Error = SecureEnclaveDeviceKeyError;
    type OperationContext = ();

    async fn check_availability(&self) -> Result<(), Self::Error> {
        let mut options = GenerateKeyOptions::default();
        options
            .set_key_type(KeyType::ec_sec_prime_random())
            .set_size_in_bits(256)
            .set_token(Token::SecureEnclave)
            .set_access_control(
                SecAccessControl::create_with_protection(
                    Some(ProtectionMode::AccessibleWhenUnlockedThisDeviceOnly),
                    security_framework::passwords::AccessControlOptions::PRIVATE_KEY_USAGE.bits(),
                )
                .map_err(|error| self.map_error(error))?,
            );
        // No location: kSecAttrIsPermanent is false, so the probe leaves no keychain item.
        let _key = SecKey::new(&options)
            .map_err(|error| SecureEnclaveDeviceKeyError::SecurityFramework(error.into()))?;
        Ok(())
    }

    async fn generate_key(
        &self,
        _: &Self::OperationContext,
        request: DeviceKeyGenerationRequest<'_>,
    ) -> Result<DeviceKeyMaterial, Self::Error> {
        self.generate(request)
    }

    async fn change_key_protection(
        &self,
        _: &Self::OperationContext,
        request: DeviceKeyProtectionChangeRequest<'_>,
    ) -> Result<DeviceKeyProtectionChangeResult, Self::Error> {
        self.generate(DeviceKeyGenerationRequest {
            profile_name: request.profile_name,
            reason: keyringd_core::service::DeviceKeyGenerationReason::Replacement,
            algorithm: request.algorithm,
            local_authentication: request.change.requested(),
        })
        .map(|new_key| DeviceKeyProtectionChangeResult::KeyReplaced {
            new_key,
            previous_handle: request.handle.clone(),
        })
    }

    async fn sign(
        &self,
        _: &Self::OperationContext,
        request: DeviceKeySigningRequest<'_>,
    ) -> Result<keyringd_core::service::DeviceKeySignature, Self::Error> {
        let key = self.find_private_key(request.handle)?;
        let local_authentication = super::key_local_authentication::key_local_authentication(&key)?;
        let digest = (request.digest)(local_authentication);
        let algorithm = match digest.len() {
            32 => Algorithm::ECDSASignatureDigestX962SHA256,
            48 => Algorithm::ECDSASignatureDigestX962SHA384,
            length => return Err(SecureEnclaveDeviceKeyError::InvalidDigestLength(length)),
        };
        let der = key.create_signature(algorithm, &digest).map_err(|error| {
            if error.code() == ERR_SEC_USER_CANCELED as isize {
                SecureEnclaveDeviceKeyError::UserCancelled
            } else {
                SecureEnclaveDeviceKeyError::SecurityFramework(error.into())
            }
        })?;
        let signature = match digest.len() {
            32 => p256::ecdsa::Signature::from_der(&der)
                .map_err(SecureEnclaveDeviceKeyError::InvalidSignature)?
                .to_bytes()
                .to_vec(),
            48 => p384::ecdsa::Signature::from_der(&der)
                .map_err(SecureEnclaveDeviceKeyError::InvalidSignature)?
                .to_bytes()
                .to_vec(),
            _ => unreachable!("digest length checked before signing"),
        };
        Ok(keyringd_core::service::DeviceKeySignature {
            signature,
            local_authentication,
        })
    }

    async fn delete_key(
        &self,
        _: &Self::OperationContext,
        handle: &DevicePrivateKeyHandle,
    ) -> Result<(), Self::Error> {
        ItemSearchOptions::new()
            .key_class(KeyClass::private())
            .application_label(handle.as_ref())
            .delete()
            .map_err(|error| self.map_error(error))
    }

    fn is_user_cancellation(&self, error: &Self::Error) -> bool {
        matches!(error, SecureEnclaveDeviceKeyError::UserCancelled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_foundation::base::TCFType;
    use core_foundation::string::CFString;

    keyringd_testkit::scenario! {
        group "SecureEnclaveDeviceKeyService / p384 hardware" {
            case "Secure Enclave hardware generates a P-384 key with the SecureEnclave token" {
                given "GenerateKeyOptions for a transient P-384 SecureEnclave key" {
                    // No set_location() → generated transiently without keychain persistence,
                    // so no keychain-access-groups entitlement is required.
                    let access_control = SecAccessControl::create_with_protection(
                        Some(ProtectionMode::AccessibleWhenUnlockedThisDeviceOnly),
                        security_framework::passwords::AccessControlOptions::PRIVATE_KEY_USAGE
                            .bits(),
                    )
                    .expect("failed to create access control");
                    let mut options = GenerateKeyOptions::default();
                    options
                        .set_key_type(KeyType::ec_sec_prime_random())
                        .set_size_in_bits(384)
                        .set_token(Token::SecureEnclave)
                        .set_access_control(access_control);
                }
                when "the key is generated" {
                    let key = match SecKey::new(&options) {
                        Ok(k) => k,
                        Err(_) => {
                            case_execution.skip("Secure Enclave P-384 not available on this hardware");
                            return;
                        }
                    };
                }
                then "kSecAttrTokenID is kSecAttrTokenIDSecureEnclave" {
                    let attrs = key.attributes();
                    let token_id: CFString = unsafe {
                        let raw = *attrs
                            .find(security_framework_sys::item::kSecAttrTokenID as *const _)
                            .expect("kSecAttrTokenID missing from key attributes");
                        CFString::wrap_under_get_rule(raw as _)
                    };
                    let expected: CFString = unsafe {
                        CFString::wrap_under_get_rule(
                            security_framework_sys::item::kSecAttrTokenIDSecureEnclave,
                        )
                    };
                    assert_eq!(
                        token_id.to_string(),
                        expected.to_string(),
                        "key token is not SecureEnclave: got {token_id}"
                    );
                }
            }
        }
    }
}
