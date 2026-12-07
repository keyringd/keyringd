use crate::scenario_steps;
use keyringd_system_tests::application::SystemTestApplication;
use keyringd_system_tests::environment::{NativeSystemTestEnvironment, SystemTestEnvironment};
use keyringd_system_tests::ssh::{SshServers, SshSession, SshTestServer};
use keyringd_testkit::scenario;

scenario! {
    group "SSH Authentication / P-384 Device Key" {
        case "Authenticates with the selected P-384 Device Key and its certificate" {
            given "a P-384 Profile created through the advanced form" {
                let (mut environment, key) =
                    scenario_steps::profile_setup::profile_fixture::create_p384::<
                        NativeSystemTestEnvironment,
                    >("ssh-p384")
                    .unwrap();
                let device_key = scenario_steps::profile_management::public_keys::copy_device_key(
                    &mut environment,
                    "ssh-p384",
                )
                .unwrap();
                let ca = scenario_steps::profile_management::public_keys::copy_ca(
                    &mut environment,
                    "ssh-p384",
                )
                .unwrap();
                let identities = environment.application().agent_identities().unwrap();
                let direct_identity = identities
                    .iter()
                    .find(|identity| identity.algorithm == "ecdsa-sha2-nistp384")
                    .unwrap();
                let certificate_identity = identities
                    .iter()
                    .find(|identity| {
                        identity.algorithm == "ecdsa-sha2-nistp384-cert-v01@openssh.com"
                    })
                    .unwrap();
            }
            then "the copied key and agent identities use the P-384 SSH formats" {
                assert!(device_key.starts_with("ecdsa-sha2-nistp384 "));
                assert!(ca.starts_with("cert-authority,"));
            }
            when "OpenSSH authenticates with the direct key and with its certificate" {
                let requests_before = key.authenticator().request_count().unwrap();
                let direct_connection = {
                    let server = environment.ssh_servers().start(&device_key).unwrap();
                    server
                        .start_client(
                            &environment.application().agent_endpoint().unwrap(),
                            direct_identity,
                            "echo keyringd-ssh-ok",
                        )
                        .unwrap()
                        .finish()
                        .unwrap()
                };
                let certificate_connection = {
                    let server = environment.ssh_servers().start(&ca).unwrap();
                    server
                        .start_client(
                            &environment.application().agent_endpoint().unwrap(),
                            certificate_identity,
                            "echo keyringd-ssh-ok",
                        )
                        .unwrap()
                        .finish()
                        .unwrap()
                };
            }
            then "both identities are accepted without another FIDO request" {
                direct_connection.assert_authenticated(direct_identity);
                certificate_connection.assert_authenticated(certificate_identity);
                assert_eq!(key.authenticator().request_count().unwrap(), requests_before);
            }
        }
    }
}
