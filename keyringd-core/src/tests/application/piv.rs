use super::fixture::*;
use super::signature_algorithms::userauth;
use crate::application::PivWaitReason;
use crate::model::roaming_key::{PivKey, PivKeyAlgorithm, RoamingKey};
use crate::service::PivKeyCreationResult;
use crate::service::PivService;
use keyringd_piv::{PivError, PivPublicKey, PivSignature};
use keyringd_ssh_agent_protocol::SshAgentSignRequest;
use p256::ecdsa::signature::Signer;
use p256::elliptic_curve::sec1::ToSec1Point;

use crate::application::{
    DeviceKeySetupConfig, ProfileSetupFailure, ProfileSetupInteractionHandler,
    ProfileSetupProgress, RoamingKeySetup,
};
struct Choose(usize);
impl ProfileSetupInteractionHandler for Choose {
    fn report_progress(&mut self, _: ProfileSetupProgress) {}
    async fn select_roaming_key(
        &mut self,
        options: Vec<String>,
    ) -> Result<usize, ApplicationError> {
        assert!(!options.is_empty());
        Ok(self.0)
    }
    async fn configure_device_key(&mut self) -> Result<DeviceKeySetupConfig, ApplicationError> {
        Ok(DeviceKeySetupConfig::default())
    }
}
fn request(roaming_key: RoamingKeySetup) -> ProfileSetupRequest {
    ProfileSetupRequest {
        display_name: "Work".into(),
        roaming_key,
    }
}
#[derive(Default)]
struct SoftwarePiv {
    empty: bool,
    waits: Arc<std::sync::Mutex<std::collections::VecDeque<PivWaitReason>>>,
    cancel_after_scan: Option<tokio_util::sync::CancellationToken>,
}
impl PivService for SoftwarePiv {
    async fn try_create_key(
        &self,
        algorithm: PivKeyAlgorithm,
    ) -> Result<PivKeyCreationResult, PivError> {
        if let Some(reason) = self.waits.lock().unwrap().pop_front() {
            if let Some(cancel) = &self.cancel_after_scan {
                cancel.cancel();
            }
            return Ok(PivKeyCreationResult::Waiting(reason));
        }
        let point = match algorithm {
            PivKeyAlgorithm::EccP256 => public256(1),
            PivKeyAlgorithm::EccP384 => public384(),
        };
        Ok(PivKeyCreationResult::Created(
            PivPublicKey::new(point).unwrap(),
        ))
    }

    async fn list_keys(&self) -> Result<Vec<(PivPublicKey, std::time::SystemTime)>, PivError> {
        if self.empty {
            return Ok(Vec::new());
        }
        Ok([public256(1), public384(), public256(3)]
            .into_iter()
            .map(|point| {
                (
                    PivPublicKey::new(point).unwrap(),
                    std::time::SystemTime::UNIX_EPOCH,
                )
            })
            .collect())
    }

    async fn sign(&self, key: &PivPublicKey, data: &[u8]) -> Result<PivSignature, PivError> {
        let execution =
            crate::execution::ExecutionId::current().expect("PIV signing requires an execution");
        tokio::task::yield_now().await;
        assert_eq!(crate::execution::ExecutionId::current(), Some(execution));
        assert_eq!(
            crate::application::ActionId::current(),
            Some(execution.action_id())
        );
        Ok(match key.algorithm() {
            PivKeyAlgorithm::EccP256 => PivSignature::EcdsaP256(
                p256::ecdsa::SigningKey::from_slice(&[1; 32])
                    .unwrap()
                    .sign(data),
            ),
            PivKeyAlgorithm::EccP384 => PivSignature::EcdsaP384(
                p384::ecdsa::SigningKey::from_slice(&[2; 48])
                    .unwrap()
                    .sign(data),
            ),
        })
    }
}

fn public384() -> Vec<u8> {
    p384::SecretKey::from_slice(&[2; 48])
        .unwrap()
        .public_key()
        .to_sec1_point(false)
        .as_bytes()
        .to_vec()
}

fn public256(seed: u8) -> Vec<u8> {
    p256::SecretKey::from_slice(&[seed; 32])
        .unwrap()
        .public_key()
        .to_sec1_point(false)
        .as_bytes()
        .to_vec()
}

async fn stored_profile(key: PivKey) -> (Arc<MemoryRepository>, ProfileId) {
    let id = ProfileId::from_stored("work".into());
    let existing =
        persisted_profile(id.clone(), "Work", DevicePrivateKeyHandle::new(vec![42])).await;
    let profile = Profile::new(
        id.clone(),
        "Work".into(),
        true,
        existing.device_key().clone(),
        RoamingKey::Piv(key),
    )
    .unwrap();
    let store = MemoryRepository::with_state(ProfilesDocument {
        schema_version: PROFILES_SCHEMA_VERSION,
        profiles: vec![profile],
    });
    (Arc::new(store), id)
}

keyringd_testkit::scenario! {
    group "PIV profile lifecycle" {
        case "Uses stored P-256 and P-384 keys" {
            async: tokio;
            timeout: std::time::Duration::from_secs(10);
            verify "reissue the certificate and sign SSH requests" {
                let p384 = public384();
                for key in [
                    PivKey::new(public256(1)).unwrap(),
                    PivKey::new(p384).unwrap(),
                ] {
                    let (store, id) = stored_profile(key.clone()).await;
                    let app = KeyringdApplication::new(
                        TrackingDeviceKeyService::default(),
                        TestPasskeyService::new(),
                        store.clone(),
                        SoftwarePiv::default(),
                    )
                    .unwrap();
                    app.replace_device_key(&Default::default(), &id).await.unwrap();
                    let json = serde_json::to_value(store.snapshot().unwrap()).unwrap();
                    let restored: ProfilesDocument = serde_json::from_value(json).unwrap();
                    let profile = &restored.profiles[0];
                    assert!(matches!(profile.roaming_key(), RoamingKey::Piv(k) if k == &key));
                    let public = key.to_ssh_public_key();
                    let certificate = profile.device_key().certificate();
                    assert_eq!(certificate.signature_key(), &public);
                    assert_eq!(certificate.signature().algorithm(), key.signature_algorithm());
                    let blob = public.into_key_blob();
                    let request = SshAgentSignRequest::new(blob.clone(), userauth(&blob), Default::default());
                    let signature = app.sign_with_roaming_key(&id, &request).await.unwrap();
                    assert_eq!(signature.algorithm(), key.signature_algorithm());
                }
            }
        }

        case "Rejects a signature from another key" {
            async: tokio;
            timeout: std::time::Duration::from_secs(10);
            verify "roll back only the new Device Key" {
                let device = TrackingDeviceKeyService::default();
                let (store, id) = stored_profile(PivKey::new(public256(3)).unwrap()).await;
                let app = KeyringdApplication::new(
                    device.clone(),
                    TestPasskeyService::new(),
                    store,
                    SoftwarePiv::default(),
                )
                .unwrap();
                let original = app.profile(&id).unwrap();
                let err = app.replace_device_key(&Default::default(), &id).await;
                assert!(matches!(err, Err(ApplicationError::InvalidAuthenticatorResponse(_))));
                assert_eq!(app.profile(&id).unwrap().device_key().handle().as_ref(), original.device_key().handle().as_ref());
                assert_eq!(device.generated_count(), 1);
                assert_eq!(device.deleted_handles().len(), 1);
                assert_eq!(device.generated_handles()[0].as_ref(), device.deleted_handles()[0].as_ref());
            }
        }

        case "PIV recovery does not fall back to Passkey discovery" {
            async: tokio;
            timeout: std::time::Duration::from_secs(10);
            verify "report a missing PIV key before prompting for device configuration" {
                let app = KeyringdApplication::new(
                    TrackingDeviceKeyService::default(), TestPasskeyService::new(),
                    Arc::new(MemoryRepository::default()),
                    SoftwarePiv { empty: true, ..Default::default() },
                ).unwrap();
                let result = app.setup_profile(&Default::default(), &Default::default(),
                    request(RoamingKeySetup::RecoverPiv), Choose(0)).await;
                assert!(matches!(result, Err(ProfileSetupFailure::Failed(ApplicationError::Piv(PivError::KeyNotFound)))));
                assert!(app.profiles().is_empty());
            }
        }

        case "Uses P-256 and P-384 across setup and recovery" {
            async: tokio;
            timeout: std::time::Duration::from_secs(10);
            verify "persist the selected key and issue its Device Key certificate" {
                for (index, point) in [public256(1), public384()].into_iter().enumerate() {
                    let key = PivKey::new(point).unwrap();
                    let create = RoamingKeySetup::CreatePiv { algorithm: key.algorithm() };
                    for method in [create, RoamingKeySetup::RecoverPiv] {
                        let store = Arc::new(MemoryRepository::default());
                        let app = KeyringdApplication::new(
                            TrackingDeviceKeyService::default(),
                            TestPasskeyService::new(),
                            store.clone(),
                            SoftwarePiv::default(),
                        ).unwrap();
                        let profile = app.setup_profile(
                            &Default::default(),
                            &Default::default(),
                            request(method),
                            Choose(index),
                        ).await.unwrap();
                        let stored = store.snapshot().unwrap();
                        assert!(matches!(stored.profiles[0].roaming_key(), RoamingKey::Piv(k) if k == &key));
                        let certificate = profile.device_key().certificate();
                        assert_eq!(certificate.signature_key(), &key.to_ssh_public_key());
                        assert_eq!(certificate.signature().algorithm(), key.signature_algorithm());
                    }
                }
            }
        }

        case "PIV creation waits for exactly one device" {
            async: tokio;
            timeout: std::time::Duration::from_secs(10);
            verify "rescan after no devices and multiple devices without prompting for selection" {
                let waits = Arc::new(std::sync::Mutex::new([PivWaitReason::NotConnected, PivWaitReason::Multiple].into()));
                let piv = SoftwarePiv { waits: Arc::clone(&waits), ..Default::default() };
                let app = KeyringdApplication::new(
                    TrackingDeviceKeyService::default(), TestPasskeyService::new(),
                    Arc::new(MemoryRepository::default()), piv,
                ).unwrap();
                app.setup_profile(&Default::default(), &Default::default(),
                    request(RoamingKeySetup::CreatePiv { algorithm: PivKeyAlgorithm::EccP256 }),
                    crate::test_support::default_setup_interaction()).await.unwrap();
                assert!(waits.lock().unwrap().is_empty());
            }
        }

        case "Cancelling PIV discovery leaves the device untouched" {
            async: tokio;
            timeout: std::time::Duration::from_secs(10);
            verify "stop polling before provisioning" {
                let device = TrackingDeviceKeyService::default();
                let cancellation = tokio_util::sync::CancellationToken::new();
                let piv = SoftwarePiv {
                    waits: Arc::new(std::sync::Mutex::new([PivWaitReason::NotConnected].into())),
                    cancel_after_scan: Some(cancellation.clone()),
                    ..Default::default()
                };
                let app = KeyringdApplication::new(device.clone(), TestPasskeyService::new(), Arc::new(MemoryRepository::default()), piv).unwrap();
                let result = app.setup_profile(&Default::default(), &cancellation, request(RoamingKeySetup::CreatePiv { algorithm: PivKeyAlgorithm::EccP256 }), crate::test_support::default_setup_interaction()).await;
                assert!(matches!(result, Err(ProfileSetupFailure::Cancelled)));
                assert_eq!(device.generated_count(), 0);
                assert!(app.profiles().is_empty());
            }
        }

        case "Rejects a signature from another key during recovery" {
            async: tokio;
            timeout: std::time::Duration::from_secs(10);
            verify "roll back only the new Device Key" {
                let device = TrackingDeviceKeyService::default();
                let app = KeyringdApplication::new(
                    device.clone(),
                    TestPasskeyService::new(),
                    Arc::new(MemoryRepository::default()),
                    SoftwarePiv::default(),
                )
                .unwrap();

                let err = app
                    .setup_profile(
                        &Default::default(),
                        &Default::default(),
                        request(RoamingKeySetup::RecoverPiv), Choose(2),
                    )
                    .await;
                assert!(matches!(
                    err,
                    Err(ProfileSetupFailure::Failed(ApplicationError::InvalidAuthenticatorResponse(_)))
                ));
                assert!(app.profiles().is_empty());
                assert_eq!(device.generated_count(), 1);
                assert_eq!(device.deleted_handles().len(), 1);
                assert_eq!(
                    device.generated_handles()[0].as_ref(),
                    device.deleted_handles()[0].as_ref()
                );
            }
        }

        case "Rejects inconsistent PIV records" {
            verify "reject unexpected fields, bad points and mismatched algorithms" {
                let key = RoamingKey::Piv(PivKey::new(public256(1)).unwrap());
                let record = serde_json::to_value(&key).unwrap();
                assert_eq!(record["type"], "piv");
                assert!(record.get("slot").is_none());
                assert!(serde_json::from_value::<RoamingKey>(record.clone()).is_ok());
                for (field, value) in [
                    ("slot", 0x82.into()),
                    ("credentialId", "abc".into()),
                    ("publicKey", "AA".into()),
                    ("signatureAlgorithm", "ecdsa-sha2-nistp384".into()),
                ] {
                    let mut json = record.clone();
                    json[field] = value;
                    assert!(serde_json::from_value::<RoamingKey>(json).is_err());
                }
            }
        }
    }
}
