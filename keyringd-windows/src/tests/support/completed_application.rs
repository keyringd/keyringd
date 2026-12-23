use std::sync::Arc;

use keyringd_core::application::KeyringdApplication;
use keyringd_core::application::ProfileSetupRequest;
use keyringd_core::application::RoamingKeyChoice;
use keyringd_core::test_support::TestPasskeyService;

use super::MemoryProfileRepository;
use super::SoftwareDeviceKey;

pub async fn completed_application(
    seed: u8,
    handle: &'static [u8],
) -> Arc<
    KeyringdApplication<
        SoftwareDeviceKey,
        TestPasskeyService,
        keyringd_core::test_support::TestPivService,
    >,
> {
    let application = KeyringdApplication::new(
        SoftwareDeviceKey::new(seed, handle),
        TestPasskeyService::new(),
        Arc::new(MemoryProfileRepository::default()),
        keyringd_core::test_support::TestPivService,
    )
    .unwrap();
    application
        .setup_profile(
            &Default::default(),
            &Default::default(),
            ProfileSetupRequest::new("Default".to_owned(), RoamingKeyChoice::CreateNew),
            keyringd_core::test_support::default_setup_interaction(),
        )
        .await
        .unwrap();
    application
}
