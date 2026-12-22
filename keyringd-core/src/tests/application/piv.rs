use super::fixture::*;
use super::signature_algorithms::userauth;
use crate::model::roaming_key::{PivKey, PivKeyAlgorithm, RoamingKey};
use crate::service::PivService;
use keyringd_piv::{PivError, PivPublicKey, PivSignature};
use keyringd_ssh_agent_protocol::SshAgentSignRequest;
use p256::ecdsa::signature::Signer;
use p256::elliptic_curve::sec1::ToSec1Point;

struct SoftwarePiv;
impl PivService for SoftwarePiv {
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
                let p384 = p384::SecretKey::from_slice(&[2; 48])
                    .unwrap()
                    .public_key()
                    .to_sec1_point(false)
                    .as_bytes()
                    .to_vec();
                for key in [
                    PivKey::new(public256(1)).unwrap(),
                    PivKey::new(p384).unwrap(),
                ] {
                    let (store, id) = stored_profile(key.clone()).await;
                    let app = KeyringdApplication::new_with_piv(
                        TrackingDeviceKeyService::default(),
                        TestPasskeyService::new(),
                        store.clone(),
                        SoftwarePiv,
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
                let app = KeyringdApplication::new_with_piv(
                    device.clone(),
                    TestPasskeyService::new(),
                    store,
                    SoftwarePiv,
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
