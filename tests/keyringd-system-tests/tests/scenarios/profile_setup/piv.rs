use crate::scenario_steps::profile_setup::{completion, form};
use keyringd_system_tests::{
    application::{
        ApplicationConfiguration, SystemTestApplication,
        features::profile_setup::{
            CompletionPageDriver, ProfileFormPageDriver, ProfileSetupInteractionPageDriver,
            ProfileSetupWindowDriver, ProfileSetupWizardDriver,
        },
    },
    authenticator::PivReader,
    environment::{NativeSystemTestEnvironment, SystemTestEnvironment},
};
use keyringd_testkit::scenario;

scenario! {
    group "Profile Setup / PIV" {
        case "Enroll a factory-state USB PIV key" {
            given "One virtual CCID reader connected to the test application" {
                let mut environment = NativeSystemTestEnvironment::new().unwrap();
                let reader = PivReader::attach().unwrap();
                let config = ApplicationConfiguration {
                    #[cfg(not(target_os = "linux"))]
                    piv_reader: Some(reader.address()),
                    ..Default::default()
                };
                environment.application().start(config).unwrap();
                environment.application().profile_setup_window().open().unwrap();
            }
            when "Set the initial PIN and create the Roaming Key" {
                form::choose_location(&mut environment, "piv-created", false, false).unwrap();
                {
                    let mut window = environment.application().profile_setup_window();
                    let mut wizard = window.wizard().unwrap();
                    let mut page = wizard.profile_form_page().unwrap();
                    page.select_usb_method(true).unwrap();
                    page.submit().unwrap();
                }
                environment.application().profile_setup_window().wizard().unwrap()
                        .interaction_page().unwrap().enter_piv_pin("654321", true).unwrap();
            }
            when "Authorize the Device Key using the newly configured PIN" {
                form::create_device_key(&mut environment, false).unwrap();
                environment.application().profile_setup_window().wizard().unwrap()
                        .interaction_page().unwrap().enter_piv_pin("654321", false).unwrap();
                completion::wait_for(&mut environment).unwrap();
                environment.application().profile_setup_window().capture_screenshot("PIV profile created").unwrap();
                environment.application().profile_setup_window().wizard().unwrap()
                    .completion_page().unwrap().done().unwrap();
            }
            then "The saved profile uses the PIV Roaming Key" {
                let stored = environment.application().stored_profiles().unwrap();
                assert_eq!(stored.len(), 1);
                assert_eq!(stored[0]["displayName"], "piv-created");
                assert_eq!(stored[0]["roamingKey"]["type"], "piv");
                reader.detach().unwrap();
            }
        }
    }
}
