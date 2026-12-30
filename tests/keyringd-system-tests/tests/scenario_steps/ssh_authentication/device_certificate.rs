use anyhow::{Context, Result};
use keyringd_system_tests::{
    application::SystemTestApplication,
    environment::SystemTestEnvironment,
    ssh::{SshServers, SshSession, SshTestServer},
};
use keyringd_testkit::{agent::AgentIdentity, ssh::SshCommandResult};

pub fn connect(
    environment: &mut impl SystemTestEnvironment,
    profile: &str,
    trusted_ca: &str,
) -> Result<(AgentIdentity, SshCommandResult)> {
    let comment = format!("keyringd {profile} device certificate");
    let identity = environment
        .application()
        .agent_identities()?
        .into_iter()
        .find(|identity| identity.comment == comment)
        .with_context(|| format!("missing {comment}"))?;
    let server = environment.ssh_servers().start(trusted_ca)?;
    let connection = server
        .start_client(
            &environment.application().agent_endpoint()?,
            &identity,
            "echo keyringd-ssh-ok",
        )?
        .finish()?;
    Ok((identity, connection))
}
