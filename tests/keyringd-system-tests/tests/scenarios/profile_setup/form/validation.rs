use crate::scenario_steps;
use keyringd_system_tests::application::ApplicationConfiguration;
use keyringd_system_tests::application::SystemTestApplication;
use keyringd_system_tests::application::features::profile_setup::ProfileFormPageDriver;
use keyringd_system_tests::application::features::profile_setup::ProfileSetupWindowDriver;
use keyringd_system_tests::application::features::profile_setup::ProfileSetupWizardDriver;
use keyringd_system_tests::environment::NativeSystemTestEnvironment;
use keyringd_system_tests::environment::SystemTestEnvironment;
use keyringd_testkit::scenario;

scenario! {
    case "Prevents creation with an empty or blank profile name" {
        given "Create a product wizard that has been opened from an empty location" {
            let mut environment = NativeSystemTestEnvironment::new().unwrap();
            let key = environment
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
        then "CREATE button is invalid for empty name" {
            scenario_steps::profile_setup::form::assert_create_enabled(&mut environment, false)
                .unwrap();
        }
        when "Enter a valid name" {
            environment
                .application()
                .profile_setup_window()
                .wizard()
                .unwrap()
                .profile_form_page()
                .unwrap()
                .enter_profile_name("Work")
                .unwrap();
        }
        then "The Create button is valid and opens the advanced settings" {
            scenario_steps::profile_setup::form::assert_create_enabled(&mut environment, true)
                .unwrap();
            environment
                .application()
                .capture_screenshot("Profile setup page")
                .unwrap();

        }
        when "Replace it with a blank name only" {
            environment
                .application()
                .profile_setup_window()
                .wizard()
                .unwrap()
                .profile_form_page()
                .unwrap()
                .enter_profile_name("   ")
                .unwrap();
        }
        then "Creation can not be started, no requests or saves from the authenticator" {
            scenario_steps::profile_setup::form::assert_create_enabled(&mut environment, false)
                .unwrap();
            assert_eq!(key.authenticator().request_count().unwrap(), 0);
            assert!(
                environment
                    .application()
                    .stored_profiles()
                    .unwrap()
                    .is_empty()
            );
            environment
                .application()
                .capture_screenshot("Whitespace-only profile name")
                .unwrap();
        }
    }

    case "Keeps names over 80 characters on the Name page" {
        given "Create a product wizard that has been opened from an empty location" {
            let mut environment = NativeSystemTestEnvironment::new().unwrap();
            let key = environment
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
            let name = "p".repeat(81);
        }
        when "Advance from Name with 81 characters" {
            let mut window = environment.application().profile_setup_window();
            let mut wizard = window.wizard().unwrap();
            let mut form = wizard.profile_form_page().unwrap();
            form.enter_profile_name(&name).unwrap();
            form.submit().unwrap();
        }
        then "The name error is shown on the editable Name page" {
            scenario_steps::profile_setup::form::assert_message(
                &mut environment,
                "Enter a profile name with 1 to 80 characters, without surrounding whitespace, line breaks, or control characters.",
            ).unwrap();
            scenario_steps::profile_setup::form::capture_page(
                &mut environment, "Create your Profile", "Profile name length validation"
            ).unwrap();
            assert!(
                environment
                    .application()
                    .stored_profiles()
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(key.authenticator().request_count().unwrap(), 0);
            environment.application().profile_setup_window().wizard().unwrap().profile_form_page().unwrap().enter_profile_name("Work").unwrap();
        }
    }
}
