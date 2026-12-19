use super::fixture::*;
use super::signature_algorithms::userauth;
use crate::model::roaming_key::{PivKey, RoamingKey};
use crate::service::PivService;
use keyringd_ssh_agent_protocol::SshAgentSignRequest;
use p256::ecdsa::signature::Signer;
use p256::elliptic_curve::sec1::ToSec1Point;

use crate::application::{
    DeviceKeySetupConfig, PasskeyCredentialCandidate, PivCandidate, ProfileSetupFailure,
    ProfileSetupInteraction, ProfileSetupProgress, RoamingKeyMethod,
};
use crate::service::PivEnrollment;
struct Choose(usize);
impl ProfileSetupInteraction for Choose {
    fn report_progress(&mut self, _: ProfileSetupProgress) {}
    async fn select_credential(
        &mut self,
        _: Vec<PasskeyCredentialCandidate>,
    ) -> Result<crate::model::roaming_key::CredentialId, ApplicationError> {
        panic!("unexpected Passkey")
    }
    async fn select_piv(&mut self, options: Vec<PivCandidate>) -> Result<usize, ApplicationError> {
        assert!(options.contains(&PivCandidate::FindPasskey));
        Ok(self.0)
    }
    async fn configure_device_key(&mut self) -> Result<DeviceKeySetupConfig, ApplicationError> {
        Ok(DeviceKeySetupConfig::default())
    }
}
fn request(method: RoamingKeyMethod) -> ProfileSetupRequest {
    let intent = if matches!(method, RoamingKeyMethod::CreatePiv { .. }) {
        RoamingKeyChoice::CreateNew
    } else {
        RoamingKeyChoice::Existing
    };
    ProfileSetupRequest {
        display_name: "Work".into(),
        roaming_key: intent,
        method,
    }
}
#[derive(Default)]
struct SoftwarePiv {
    scans: std::sync::Mutex<std::collections::VecDeque<Vec<u32>>>,
    cancel_after_scan: Option<tokio_util::sync::CancellationToken>,
}
impl PivEnrollment for SoftwarePiv {
    fn creation_devices(&self) -> Result<Vec<u32>, ApplicationError> {
        let devices = self
            .scans
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| vec![123]);
        if let Some(cancel) = &self.cancel_after_scan {
            cancel.cancel();
        }
        Ok(devices)
    }
    fn recovery_candidates(&self) -> Result<Vec<PivCandidate>, ApplicationError> {
        Ok(vec![
            self.create(123, false, &Default::default())?,
            self.create(123, true, &Default::default())?,
            PivKey::new(0x82, public256(3)).unwrap(),
        ]
        .into_iter()
        .map(|key| PivCandidate::Recover { serial: 123, key })
        .collect())
    }
    fn create(
        &self,
        serial: u32,
        p384: bool,
        _: &tokio_util::sync::CancellationToken,
    ) -> Result<PivKey, ApplicationError> {
        assert_eq!(serial, 123);
        Ok(if p384 {
            PivKey::new(
                0x95,
                p384::SecretKey::from_slice(&[2; 48])
                    .unwrap()
                    .public_key()
                    .to_sec1_point(false)
                    .as_bytes()
                    .to_vec(),
            )
            .unwrap()
        } else {
            PivKey::new(0x82, public256(1)).unwrap()
        })
    }
}

impl PivService for SoftwarePiv {
    fn enrollment(&self) -> Option<&dyn PivEnrollment> {
        Some(self)
    }
    fn sign(
        &self,
        key: &PivKey,
        data: &[u8],
    ) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
        if key.slot() == 0x82 {
            let signature: p256::ecdsa::Signature =
                p256::ecdsa::SigningKey::from_slice(&[1; 32])?.sign(data);
            Ok(signature.to_der().as_bytes().to_vec())
        } else {
            let signature: p384::ecdsa::Signature =
                p384::ecdsa::SigningKey::from_slice(&[2; 48])?.sign(data);
            Ok(signature.to_der().as_bytes().to_vec())
        }
    }
}

fn public256(seed: u8) -> Vec<u8> {
    p256::SecretKey::from_slice(&[seed; 32])
        .unwrap()
        .public_key()
        .to_sec1_point(false)
        .as_bytes()
        .to_vec()
}

keyringd_testkit::scenario! {
    group "PIV profile lifecycle" {
        case "Uses P-256 and P-384 across setup and recovery" {
            async: tokio;
            timeout: std::time::Duration::from_secs(10);
            verify "check the stored profile, reissue its certificate and sign SSH requests" {
                let store = Arc::new(MemoryRepository::default());
                let device = TrackingDeviceKeyService::default();
                let app = KeyringdApplication::new_with_piv(
                    device.clone(),
                    TestPasskeyService::new(),
                    store.clone(),
                    Some(Arc::new(SoftwarePiv::default())),
                )
                .unwrap();
                let context = Default::default();
                let p384 = p384::SecretKey::from_slice(&[2; 48])
                    .unwrap()
                    .public_key()
                    .to_sec1_point(false)
                    .as_bytes()
                    .to_vec();
                for key in [
                    PivKey::new(0x82, public256(1)).unwrap(),
                    PivKey::new(0x95, p384).unwrap(),
                ] {
                    for method in [RoamingKeyMethod::CreatePiv{p384:key.slot()==0x95},RoamingKeyMethod::DiscoverUsb] {let index=usize::from(method==RoamingKeyMethod::DiscoverUsb && key.slot()==0x95);
                        let profile = app
                            .setup_profile(
                                &context,
                                &Default::default(),
                                request(method), Choose(index),
                            )
                            .await
                            .unwrap();
                        let id = profile.id();
                        let json = serde_json::to_value(store.snapshot().unwrap()).unwrap();
                        let record = &json["profiles"][0]["roamingKey"];
                        assert_eq!(record["type"], "piv");
                        assert_eq!(record.as_object().unwrap().len(), 4);
                        let restored: ProfilesDocument = serde_json::from_value(json).unwrap();
                        assert!(matches!(restored.profiles[0].roaming_key(),RoamingKey::Piv(k) if k==&key));
                        let public = key.to_ssh_public_key();
                        assert_eq!(profile.device_key().certificate().signature_key(), &public);
                        app.replace_device_key(&context, id).await.unwrap();
                        let current = app.profile(id).unwrap();
                        assert_eq!(
                            current.device_key().certificate().signature().algorithm(),
                            key.signature_algorithm()
                        );
                        let blob = public.into_key_blob();
                        let request =
                            SshAgentSignRequest::new(blob.clone(), userauth(&blob), Default::default());
                        let signature = app.sign_with_roaming_key(id, &request).await.unwrap();
                        assert_eq!(signature.algorithm(), key.signature_algorithm());
                        app.remove_profile(&context, id).await.unwrap();
                        assert!(app.profiles().is_empty());
                    }
                }
            }
        }

        case "PIV creation waits for exactly one device" {
            async: tokio;
            timeout: std::time::Duration::from_secs(10);
            verify "rescan after no devices and multiple devices without prompting for selection" {
                let piv = Arc::new(SoftwarePiv {
                    scans: std::sync::Mutex::new([vec![], vec![456, 123], vec![123]].into()),
                    ..Default::default()
                });
                let app = KeyringdApplication::new_with_piv(
                    TrackingDeviceKeyService::default(), TestPasskeyService::new(),
                    Arc::new(MemoryRepository::default()), Some(piv.clone()),
                ).unwrap();
                app.setup_profile(&Default::default(), &Default::default(),
                    request(RoamingKeyMethod::CreatePiv { p384: false }),
                    crate::test_support::default_setup_interaction()).await.unwrap();
                assert!(piv.scans.lock().unwrap().is_empty());
            }
        }

        case "Cancelling PIV discovery leaves the device untouched" {
            async: tokio;
            timeout: std::time::Duration::from_secs(10);
            verify "cancel before provisioning, even with one available token" {
                let device = TrackingDeviceKeyService::default();
                let cancellation = tokio_util::sync::CancellationToken::new();
                let piv = SoftwarePiv {
                    cancel_after_scan: Some(cancellation.clone()),
                    ..Default::default()
                };
                let app = KeyringdApplication::new_with_piv(device.clone(), TestPasskeyService::new(), Arc::new(MemoryRepository::default()), Some(Arc::new(piv))).unwrap();
                let result = app.setup_profile(&Default::default(), &cancellation, request(RoamingKeyMethod::CreatePiv{p384:false}), crate::test_support::default_setup_interaction()).await;
                assert!(matches!(result,Err(ProfileSetupFailure::Cancelled)));
                assert_eq!(device.generated_count(),0);
                assert!(app.profiles().is_empty());
            }
        }

        case "Rejects a signature from another key" {
            async: tokio;
            timeout: std::time::Duration::from_secs(10);
            verify "roll back only the new Device Key" {
                let device = TrackingDeviceKeyService::default();
                let app = KeyringdApplication::new_with_piv(
                    device.clone(),
                    TestPasskeyService::new(),
                    Arc::new(MemoryRepository::default()),
                    Some(Arc::new(SoftwarePiv::default())),
                )
                .unwrap();

                let err = app
                    .setup_profile(
                        &Default::default(),
                        &Default::default(),
                        request(RoamingKeyMethod::DiscoverUsb),Choose(2),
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
            verify "reject reserved slots, Passkey fields, bad points and mismatched algorithms" {
                let key = RoamingKey::Piv(PivKey::new(0x82, public256(1)).unwrap());
                for (field, value) in [
                    ("slot", 0x9c.into()),
                    ("slot", 0x81.into()),
                    ("slot", 0x96.into()),
                    ("credentialId", "abc".into()),
                    ("publicKey", "AA".into()),
                    ("signatureAlgorithm", "ecdsa-sha2-nistp384".into()),
                ] {
                    let mut json = serde_json::to_value(&key).unwrap();
                    json[field] = value;
                    assert!(serde_json::from_value::<RoamingKey>(json).is_err());
                }
            }
        }
    }
}
