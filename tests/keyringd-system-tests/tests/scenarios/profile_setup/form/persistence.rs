use keyringd_system_tests::application::ApplicationConfiguration;
use keyringd_system_tests::application::SystemTestApplication;
use keyringd_system_tests::application::features::profile_setup::ProfileSetupWindowDriver;
use keyringd_system_tests::application::features::profile_setup::ProfileSetupWizardDriver;
use keyringd_system_tests::application::features::profile_setup::{
    CompletionPageDriver, ProfileFormPageDriver,
};

use crate::scenario_steps;
use keyringd_system_tests::environment::NativeSystemTestEnvironment;
use keyringd_system_tests::environment::SystemTestEnvironment;
use keyringd_testkit::scenario;

scenario! {
    case "Trims the profile name and displays a single saved profile" {
        given "Create a product wizard that has been opened from an empty location" {
            let mut environment = NativeSystemTestEnvironment::new().unwrap();
            let _key = environment
                .authenticators()
                .create_security_key(Default::default())
                .unwrap();
            let configuration = ApplicationConfiguration::default();
            environment.application().start(configuration).unwrap();
            environment
                .application()
                .profile_setup_window()
                .open()
                .unwrap();
        }
        when "Enter a name with a space to open advanced settings" {
            environment
                .application()
                .profile_setup_window()
                .wizard()
                .unwrap()
                .profile_form_page()
                .unwrap()
                .enter_profile_name(" Work ")
                .unwrap();
            environment
                .application()
                .capture_screenshot("Profile setup page")
                .unwrap();

            environment.application().profile_setup_window().wizard().unwrap().profile_form_page().unwrap().submit().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(500));
            environment.application().capture_screenshot("Key intent").unwrap();
            environment.application().profile_setup_window().wizard().unwrap().profile_form_page().unwrap().select_new_passkey().unwrap();
            environment.application().profile_setup_window().wizard().unwrap().profile_form_page().unwrap().submit().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(500));
            environment.application().capture_screenshot("Roaming Key location").unwrap();
            environment.application().profile_setup_window().wizard().unwrap().profile_form_page().unwrap().select_location(false).unwrap();
            environment.application().profile_setup_window().wizard().unwrap().profile_form_page().unwrap().show_ca_settings().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(500));
            environment.application().capture_screenshot("CA advanced settings").unwrap();
            environment.application().profile_setup_window().wizard().unwrap().profile_form_page().unwrap().submit().unwrap();
        }
        then "Device Key settings follow registration" {
            scenario_steps::profile_setup::progress::wait_for_step(
                &mut environment,
                keyringd_system_tests::application::features::profile_setup::ProfileSetupStep::DeviceSettings,
            ).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(500));
            environment.application().capture_screenshot("Device Key settings").unwrap();
            environment.application().profile_setup_window().wizard().unwrap()
                .profile_form_page().unwrap().show_advanced_settings().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(500));
            environment.application().capture_screenshot("Device Key advanced settings").unwrap();
        }
        when "Create the Device Key with the default format" {
            scenario_steps::profile_setup::form::create_device_key(&mut environment, false).unwrap();
        }
        then "Profile name and available operations are displayed on the completion screen" {
            let completed = environment
                .application()
                .profile_setup_window()
                .wizard()
                .unwrap()
                .completion_page()
                .unwrap()
                .content()
                .unwrap();
            assert!(completed.messages.iter().any(|text| text.contains("Work")), "{completed:?}");
            assert!(completed.public_keys_enabled && completed.done_enabled, "{completed:?}");
            environment
                .application()
                .capture_screenshot("Setup completed")
                .unwrap();
        }
        when "Return to the list from the completion screen" {
            environment
                .application()
                .profile_setup_window()
                .wizard()
                .unwrap()
                .completion_page()
                .unwrap()
                .done()
                .unwrap();
        }
        then "There is only one normalized name in the list and saved contents." {
            scenario_steps::profile_management::profile_list::assert_visible(
                &environment.application().profiles_window().unwrap(),
                "Work",
            )
            .unwrap();
            scenario_steps::profile_management::profile_list::assert_absent(
                &environment.application().profiles_window().unwrap(),
                " Work ",
            )
            .unwrap();
            let stored = environment.application().stored_profiles().unwrap();
            assert_eq!(stored.len(), 1);
            assert_eq!(stored[0]["displayName"], "Work");
            environment
                .application()
                .capture_screenshot("Created normalized profile")
                .unwrap();
        }
    }
}
