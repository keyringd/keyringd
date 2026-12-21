use super::fixture::*;
use super::signature_algorithms::userauth;
use crate::model::roaming_key::{PivKey, PivKeyAlgorithm, RoamingKey};
use crate::service::PivService;
use keyringd_ssh_agent_protocol::{SshAgentSignRequest, SshSignatureAlgorithm};
use p256::ecdsa::signature::Signer;
use p256::elliptic_curve::sec1::ToSec1Point;

struct SoftwarePiv;
impl PivService for SoftwarePiv {
    fn sign(
        &self,
        key: &PivKey,
        data: &[u8],
    ) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
        let execution =
            crate::execution::ExecutionId::current().expect("PIV signing requires an execution");
        assert_eq!(
            crate::application::ActionId::current(),
            Some(execution.action_id())
        );
        if key.algorithm() == PivKeyAlgorithm::EccP256 {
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
                    Some(Arc::new(SoftwarePiv)),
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
                    PivKey::new(public256(1)).unwrap(),
                    PivKey::new(p384).unwrap(),
                ] {
                    for _ in 0..2 {
                        let profile = app
                            .setup_piv_profile(
                                &context,
                                &Default::default(),
                                "Work".into(),
                                key.clone(),
                                SshSignatureAlgorithm::EcdsaSha2NistP256,
                            )
                            .await
                            .unwrap();
                        let id = profile.id();
                        let json = serde_json::to_value(store.snapshot().unwrap()).unwrap();
                        let record = &json["profiles"][0]["roamingKey"];
                        assert_eq!(record["type"], "piv");
                        assert_eq!(record.as_object().unwrap().len(), 3);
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

        case "Rejects a signature from another key" {
            async: tokio;
            timeout: std::time::Duration::from_secs(10);
            verify "roll back only the new Device Key" {
                let device = TrackingDeviceKeyService::default();
                let app = KeyringdApplication::new_with_piv(
                    device.clone(),
                    TestPasskeyService::new(),
                    Arc::new(MemoryRepository::default()),
                    Some(Arc::new(SoftwarePiv)),
                )
                .unwrap();
                let key = PivKey::new(public256(3)).unwrap();
                let err = app
                    .setup_piv_profile(
                        &Default::default(),
                        &Default::default(),
                        "Work".into(),
                        key,
                        SshSignatureAlgorithm::EcdsaSha2NistP256,
                    )
                    .await;
                assert!(matches!(
                    err,
                    Err(ApplicationError::InvalidAuthenticatorResponse(_))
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
