use crate::scenario_steps::{
    profile_management::public_keys, profile_setup::piv, ssh_authentication::piv_key,
};
use keyringd_system_tests::{
    application::SystemTestApplication, environment::SystemTestEnvironment,
};
use keyringd_testkit::{evidence_log, evidence_text, scenario};

scenario! {
    group "SSH Authentication / PIV" {
        case "Authenticate directly with the PIV key through the SSH agent" {
            given "A server trusting only the PIV public key" {
                let (mut environment, reader) = piv::start().unwrap();
                piv::enroll(&mut environment, "original").unwrap();
                let original = public_keys::read(&mut environment, "original").unwrap();
                evidence_text!("Trusted PIV key", &original.roaming_key);
            }
            when "Connect over SSH and approve the signature with the PIV PIN" {
                let (identity, connection) = piv_key::connect(&mut environment, &original.roaming_key).unwrap();
            }
            then "The server accepts the PIV public key directly" {
                evidence_log!("PIV SSH authentication", &connection.stderr);
                evidence_log!("sshd authentication log", &connection.server_log);
                connection.assert_authenticated(&identity);
                reader.detach().unwrap();
            }
        }
        case "Authenticate with a persisted PIV key after restarting Keyringd" {
            given "A server trusting only the PIV public key" {
                let (mut environment, reader) = piv::start().unwrap();
                piv::enroll(&mut environment, "original").unwrap();
                let original = public_keys::read(&mut environment, "original").unwrap();
                evidence_text!("Trusted PIV key", &original.roaming_key);
            }
            when "Restart Keyringd with the same card attached" {
                environment.application().restart().unwrap();
                let saved = environment.application().stored_profiles().unwrap();
                assert_eq!(saved.len(), 1);
                assert_eq!(saved[0]["roamingKey"]["type"], "piv");
            }
            when "Connect over SSH and approve the signature with the PIV PIN" {
                let (identity, connection) = piv_key::connect(&mut environment, &original.roaming_key).unwrap();
            }
            then "The server accepts the original public key directly" {
                evidence_log!("PIV SSH authentication", &connection.stderr);
                evidence_log!("sshd authentication log", &connection.server_log);
                connection.assert_authenticated(&identity);
                reader.detach().unwrap();
            }
        }
    }
}
