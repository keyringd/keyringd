use crate::scenario_steps::profile_setup::form::capture_page;
use keyringd_system_tests::application::ApplicationConfiguration;
use keyringd_system_tests::application::SystemTestApplication;
use keyringd_system_tests::application::features::profile_setup::ProfileSetupWindowDriver;
use keyringd_system_tests::application::features::profile_setup::ProfileSetupWizardDriver;
use keyringd_system_tests::application::features::profile_setup::UsbKeyMethod;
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
        when "Enter a name with surrounding spaces" {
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

            scenario_steps::profile_setup::form::submit(&mut environment).unwrap();
        }
        then "Choose to create a Roaming Key and inspect the default CA options" {
            capture_page(&mut environment, "Set up your Roaming Key", "Key intent").unwrap();
            {
                let mut window = environment.application().profile_setup_window();
                let mut wizard = window.wizard().unwrap();
                let mut form = wizard.profile_form_page().unwrap();
                form.select_new_roaming_key().unwrap();
                form.submit().unwrap();
            }
            capture_page(&mut environment, "Where do you want to create your Roaming Key?", "Roaming Key location").unwrap();
            {
                let mut window = environment.application().profile_setup_window();
                let mut wizard = window.wizard().unwrap();
                let mut form = wizard.profile_form_page().unwrap();
                form.select_location(false).unwrap();
                form.submit().unwrap();
                form.select_usb_method(UsbKeyMethod::Piv).unwrap();
                form.show_ca_settings().unwrap();
                form.capture_settings("PIV CA advanced settings").unwrap();
                form.close_settings(false).unwrap();
            }
            capture_page(&mut environment, "How do you want to use your security key?", "USB key method").unwrap();
            {
                let mut window = environment.application().profile_setup_window();
                let mut wizard = window.wizard().unwrap();
                let form = wizard.profile_form_page().unwrap();
                form.select_usb_method(UsbKeyMethod::Passkey).unwrap();
                form.show_ca_settings().unwrap();
                form.capture_settings("CA advanced settings").unwrap();
                form.close_settings(true).unwrap();
            }
        }
        when "Register with the default CA format" {
            scenario_steps::profile_setup::form::submit(&mut environment).unwrap();
        }
        then "Device Key settings follow registration" {
            capture_page(&mut environment, "Set up your Device Key", "Device Key settings").unwrap();
            let mut window = environment.application().profile_setup_window();
            let mut wizard = window.wizard().unwrap();
            let form = wizard.profile_form_page().unwrap();
            #[cfg(target_os = "macos")]
            form.toggle_local_authentication(true).unwrap();
            form.show_advanced_settings().unwrap();
            form.capture_settings("Device Key advanced settings").unwrap();
            form.select_p384_signature_format().unwrap();
            form.close_settings(false).unwrap();
            #[cfg(target_os = "macos")]
            form.toggle_local_authentication(false).unwrap();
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
            assert!(environment.application().agent_identities().unwrap().iter().any(|identity|
                identity.algorithm == "ecdsa-sha2-nistp256-cert-v01@openssh.com"
            ), "Cancelling Advanced must retain the default Device Key format");
            environment
                .application()
                .capture_screenshot("Created normalized profile")
                .unwrap();
        }
    }
}
