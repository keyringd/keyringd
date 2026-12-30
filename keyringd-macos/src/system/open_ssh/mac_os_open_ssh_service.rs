use super::{SshAgentSocketProvider, ssh_agent_socket::SshAgentSocket};
use keyringd_core::service::{OpenSshService, SshConnectionTest, SshConnectionTestResult};
use std::{
    io,
    path::{Path, PathBuf},
};

pub(crate) struct MacOsOpenSshService {
    ssh_agent_socket: SshAgentSocket,
    ssh_agent_socket_provider: Box<dyn SshAgentSocketProvider>,
    ssh_config_path: Option<PathBuf>,
}

impl MacOsOpenSshService {
    pub(crate) fn new(
        home: &Path,
        keyringd_socket_path: &Path,
        ssh_agent_socket_provider: impl SshAgentSocketProvider + 'static,
        ssh_config_path: Option<PathBuf>,
    ) -> Self {
        Self {
            ssh_agent_socket: SshAgentSocket::new(
                home.join("Library/Application Support/keyringd"),
                keyringd_socket_path.to_owned(),
            ),
            ssh_agent_socket_provider: Box::new(ssh_agent_socket_provider),
            ssh_config_path,
        }
    }

    pub(crate) fn validate_selection(&self) -> io::Result<PathBuf> {
        let native_socket_path = self.ssh_agent_socket_provider.native_socket()?;
        let selected_socket_path = self
            .ssh_agent_socket_provider
            .selected_socket()?
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "The login session has not published SSH_AUTH_SOCK yet.",
                )
            })?;
        if !Self::same_path(Path::new(&selected_socket_path), &native_socket_path)? {
            return Err(io::Error::other(
                "SSH_AUTH_SOCK is managed by another agent. Keyringd left that agent unchanged.",
            ));
        }
        Ok(native_socket_path)
    }

    fn same_path(left: &Path, right: &Path) -> io::Result<bool> {
        // Compare directories without following the socket symlink itself.
        Ok(left.file_name() == right.file_name()
            && left.parent().map(Path::canonicalize).transpose()?
                == right.parent().map(Path::canonicalize).transpose()?)
    }
}

impl OpenSshService for MacOsOpenSshService {
    type Error = io::Error;

    fn configure(&self) -> io::Result<()> {
        let native_socket_path = self.validate_selection()?;
        self.ssh_agent_socket.configure(&native_socket_path)
    }

    fn unconfigure(&self) -> io::Result<()> {
        self.ssh_agent_socket
            .unconfigure(&self.ssh_agent_socket_provider.native_socket()?)
    }

    fn has_managed_agent_configuration(&self) -> io::Result<bool> {
        self.ssh_agent_socket
            .is_own_link(&self.ssh_agent_socket_provider.native_socket()?)
    }

    async fn test_connection(
        &self,
        host: String,
        public_identity: String,
    ) -> SshConnectionTestResult {
        let selected_socket_path = match self.ssh_agent_socket_provider.selected_socket() {
            Ok(socket) => socket,
            Err(error) => {
                return SshConnectionTestResult::ClientConfigurationProblem(
                    keyringd_core::util::report_user_error(
                        &error,
                        "Could not read the login session's SSH_AUTH_SOCK setting.",
                    ),
                );
            }
        };
        let ssh = || {
            let mut command = tokio::process::Command::new("/usr/bin/ssh");
            if let Some(ssh_config_path) = self.ssh_config_path.as_deref() {
                command.arg("-F").arg(if ssh_config_path.exists() {
                    ssh_config_path
                } else {
                    Path::new("/dev/null")
                });
            }
            match &selected_socket_path {
                Some(socket) => command.env("SSH_AUTH_SOCK", socket),
                None => command.env_remove("SSH_AUTH_SOCK"),
            };
            command
        };
        let configuration_output = {
            let mut command = ssh();
            command.args(["-G", "--", &host]);
            SshConnectionTest::output(command, std::time::Duration::from_secs(15)).await
        };
        let configuration = match configuration_output {
            Ok(output) if output.status.success() => {
                String::from_utf8_lossy(&output.stdout).into_owned()
            }
            Ok(output) => {
                return SshConnectionTestResult::ClientConfigurationProblem(
                    keyringd_core::util::report_user_error(
                        &String::from_utf8_lossy(&output.stderr),
                        "Could not read the SSH configuration. Check the Host and Include rules in your SSH configuration, then try again.",
                    ),
                );
            }
            Err(error) => {
                return SshConnectionTestResult::ClientConfigurationProblem(
                    keyringd_core::util::report_user_error(
                        &error,
                        "Could not start OpenSSH. Check that OpenSSH is installed and available, then try again.",
                    ),
                );
            }
        };
        let identity_agent = configuration.lines().find_map(|line| {
            let (key, value) = line.split_once(' ')?;
            key.eq_ignore_ascii_case("identityagent")
                .then(|| value.trim())
        });
        let effective_agent_socket = match identity_agent {
            None | Some("SSH_AUTH_SOCK" | "$SSH_AUTH_SOCK" | "${SSH_AUTH_SOCK}") => {
                selected_socket_path.as_deref()
            }
            value => value,
        };
        let keyringd_socket_path = self.ssh_agent_socket.path();
        let uses_keyringd = match effective_agent_socket
            .filter(|value| !value.is_empty() && *value != "none")
        {
            Some(effective_agent_socket) => {
                match super::agent_socket_matches::agent_socket_matches(
                    Path::new(effective_agent_socket),
                    keyringd_socket_path,
                ) {
                    Ok(matches) => matches,
                    Err(error) => {
                        return SshConnectionTestResult::ClientConfigurationProblem(format!(
                            "Could not compare the SSH agent socket paths: {error}\n\nSSH agent socket: {effective_agent_socket:?}\nkeyringd socket: {keyringd_socket_path:?}",
                        ));
                    }
                }
            }
            None => false,
        };
        if !uses_keyringd {
            return SshConnectionTestResult::ClientConfigurationProblem(format!(
                "SSH is not using Keyringd. Open Configure SSH Clients to select Keyringd. Check ~/.ssh/config for an IdentityAgent override.\n\nLogin session SSH_AUTH_SOCK: {}\nIdentityAgent: {}\nkeyringd socket: {}",
                selected_socket_path.as_deref().unwrap_or("(not set)"),
                identity_agent.unwrap_or("(use SSH_AUTH_SOCK)"),
                keyringd_socket_path.display(),
            ));
        }

        let ssh_connection_test = match SshConnectionTest::new(&public_identity) {
            Ok(ssh_connection_test) => ssh_connection_test,
            Err(error) => {
                return SshConnectionTestResult::ConnectionFailed(
                    keyringd_core::util::report_user_error(
                        &error,
                        "Could not prepare the SSH connection test.",
                    ),
                );
            }
        };
        ssh_connection_test.execute(ssh(), &host).await
    }
}
