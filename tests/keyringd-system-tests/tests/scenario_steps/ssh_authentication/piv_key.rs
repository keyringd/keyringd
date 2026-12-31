use crate::scenario_steps::profile_setup::piv;
use anyhow::{Context, Result};
use keyringd_system_tests::{
    application::SystemTestApplication,
    environment::SystemTestEnvironment,
    ssh::{SshServers, SshSession, SshTestServer},
};
use keyringd_testkit::{agent::AgentIdentity, ssh::SshCommandResult};

pub fn connect(
    environment: &mut impl SystemTestEnvironment,
    trusted_key: &str,
) -> Result<(AgentIdentity, SshCommandResult)> {
    let public_key = AgentIdentity::from_openssh(trusted_key)?.public_key;
    let identity = environment
        .application()
        .agent_identities()?
        .into_iter()
        .find(|id| id.public_key == public_key)
        .context("PIV identity missing from SSH agent")?;
    let server = environment.ssh_servers().start(trusted_key)?;
    let ssh = server.start_client(
        &environment.application().agent_endpoint()?,
        &identity,
        "echo keyringd-ssh-ok",
    )?;
    piv::approve_prompt(
        &environment.application().piv_pin_prompt_window()?,
        "PIV PIN for SSH authentication",
    )?;
    Ok((identity, ssh.finish()?))
}
