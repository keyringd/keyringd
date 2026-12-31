use crate::scenario_steps::profile_setup::{form, piv};
use crate::scenario_steps::{profile_management::public_keys, profile_setup::RecoverySources};
use keyringd_system_tests::application::features::profile_setup::{
    ProfileSetupWizardDriver, RoamingKeySelectionPageDriver,
};
use keyringd_system_tests::{
    application::{SystemTestApplication, features::profile_setup::ProfileSetupWindowDriver},
    environment::SystemTestEnvironment,
};
use keyringd_testkit::{evidence_text, scenario};

scenario! {
    group "Profile Recovery / PIV" {
        case "Recover each of two PIV keys by its creation time" {
            given "Two PIV keys with different creation times on one card" {
                let (mut environment, reader) = piv::start().unwrap();
                environment.application().profile_setup_window().open().unwrap();
                let sources = RecoverySources::create_piv(&mut environment);
                environment.application().reset_profiles().unwrap();
            }
            when "Recover the newer key first and then the older key" {
                for (index, name) in [(1, "newer"), (0, "older")] {
                    environment.application().profile_setup_window().open().unwrap();
                    piv::submit_recovery(&mut environment, name).unwrap();
                    form::capture_page(&mut environment, "Choose a PIV key", "Two PIV recovery candidates").unwrap();
                    {
                        let mut window = environment.application().profile_setup_window();
                        let mut wizard = window.wizard().unwrap();
                        let selection = wizard.roaming_key_selection_page().unwrap();
                        let actual = selection.candidate_labels().unwrap();
                        evidence_text!("Displayed PIV keys", actual.join("\n"));
                        let labels = sources.match_candidates(&actual);
                        selection.select_roaming_key(&labels[index]).unwrap();
                        selection.continue_recovery().unwrap();
                    }
                    form::create_device_key(&mut environment, false).unwrap();
                    piv::enter_pin(&mut environment).unwrap();
                    piv::finish(&mut environment, name).unwrap();
                }
            }
            then "Each recovered profile uses the selected Roaming Key and CA" {
                let profiles = environment.application().stored_profiles().unwrap();
                assert_eq!(profiles.len(), 2);
                for (index, name) in [(0, "older"), (1, "newer")] {
                    let profile = profiles.iter().find(|p| p["displayName"] == name).unwrap();
                    assert_eq!(profile["roamingKey"], sources.roaming_keys[index]);
                    let recovered = public_keys::read(&mut environment, name).unwrap();
                    assert_eq!(recovered.ca, sources.trust[index].ca);
                }
                reader.detach().unwrap();
            }
        }
    }
}
