use crate::scenario_steps::{
    profile_management::{profile_repository, public_keys},
    profile_setup::piv,
    ssh_authentication::device_certificate,
};
use keyringd_system_tests::{
    application::{
        SystemTestApplication,
        features::profiles::{
            ProfileDetailsWindowDriver, ProfilesWindowDriver, ReplaceDeviceKeyWindowDriver,
            TrustEntriesWindowDriver,
        },
    },
    environment::SystemTestEnvironment,
    ssh::{SshServers, SshSession, SshTestServer},
};
use keyringd_testkit::{agent::AgentIdentity, evidence_log, evidence_text, scenario};

scenario! {
    group "Profile Management / Device Key Replacement" {
        case "Replace the Device Key using a PIV Roaming Key" {
            given "A PIV profile with an existing Device Key" {
                let (mut environment, reader) = piv::start().unwrap();
                piv::enroll(&mut environment, "original").unwrap();
                let original = public_keys::read(&mut environment, "original").unwrap();
                let stored = environment.application().stored_profiles().unwrap().remove(0);
            }
            when "Confirm replacement and approve it with the PIV PIN" {
                let mut profiles = environment.application().profiles_window().unwrap();
                let mut details = profiles.open_details("original").unwrap();
                let mut replacement = details.open_replacement().unwrap();
                replacement.capture_screenshot("Replace Device Key confirmation").unwrap();
                replacement.confirm().unwrap();
                piv::approve_prompt(&replacement.piv_pin_prompt_window().unwrap(), "PIV PIN for Device Key replacement").unwrap();
            }
            then "The replacement completes and the public keys are available" {
                let result = replacement.result().unwrap();
                assert!(result.messages.iter().any(|text| text == "Device Key Replaced"));
                assert!(result.public_keys_enabled && result.close_enabled);
                replacement.capture_screenshot("Device Key replaced with PIV approval").unwrap();
                replacement.open_trust_entries("original").unwrap().close().unwrap();
                details.close().unwrap();
            }
            then "The profile retains its CA and PIV key and stores a new Device Key" {
                profile_repository::wait_for(&mut environment, |profiles| {
                    profiles.len() == 1 && profiles[0]["deviceKey"]["handle"] != stored["deviceKey"]["handle"]
                }).unwrap();
                let updated = public_keys::read(&mut environment, "original").unwrap();
                assert_eq!(updated.ca, original.ca);
                assert_eq!(updated.roaming_key, original.roaming_key);
                assert_ne!(AgentIdentity::from_openssh(&updated.device).unwrap().public_key,
                           AgentIdentity::from_openssh(&original.device).unwrap().public_key);
                evidence_text!("Original Device Key", &original.device);
                evidence_text!("Replacement Device Key", &updated.device);
            }
            when "Disconnect the reader and connect to a server trusting the original CA" {
                reader.detach().unwrap();
                let (identity, connection) = device_certificate::connect(&mut environment, "original", &original.ca).unwrap();
            }
            then "The replacement Device Certificate authenticates without the PIV key" {
                evidence_log!("Device Certificate SSH", &connection.stderr);
                evidence_log!("sshd authentication log", &connection.server_log);
                connection.assert_authenticated(&identity);
            }
            when "Offer the new Device Key to servers trusting the new and old direct keys" {
                let new_key = AgentIdentity::from_openssh(&updated.device).unwrap();
                let identities = environment.application().agent_identities().unwrap();
                let device = identities.iter().find(|id| id.public_key == new_key.public_key).unwrap();
                let endpoint = environment.application().agent_endpoint().unwrap();
                let direct = environment.ssh_servers().start(&updated.device).unwrap()
                    .start_client(&endpoint, device, "echo keyringd-ssh-ok").unwrap().finish().unwrap();
                let rejected = environment.ssh_servers().start(&original.device).unwrap()
                    .start_client(&endpoint, device, "echo keyringd-ssh-ok").unwrap().finish().unwrap();
            }
            then "Only the server configured with the new public key accepts it" {
                evidence_log!("New Device Key SSH", &direct.stderr);
                evidence_log!("New Device Key sshd log", &direct.server_log);
                evidence_log!("Old registration rejected", &rejected.stderr);
                direct.assert_authenticated(device);
                assert!(!rejected.status.success());
                assert!(rejected.stdout.is_empty());
                assert!(rejected.stderr.contains("Permission denied (publickey)"), "{}", rejected.stderr);
                assert!(!rejected.server_log.contains("Accepted publickey"));
            }
        }
    }
}
