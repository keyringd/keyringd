use super::SshAgentSocketProvider;
use std::{io, path::PathBuf, process::Command};

pub(crate) struct LaunchctlSshAgentSocketProvider;

impl SshAgentSocketProvider for LaunchctlSshAgentSocketProvider {
    fn selected_socket(&self) -> io::Result<Option<String>> {
        let output = Command::new("/bin/launchctl")
            .args(["getenv", "SSH_AUTH_SOCK"])
            .output()?;
        if !(output.status.success() || output.status.code() == Some(1) && output.stderr.is_empty())
        {
            return Err(io::Error::other(format!(
                "Could not read SSH_AUTH_SOCK: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        let value = String::from_utf8(output.stdout).map_err(io::Error::other)?;
        Ok((!value.trim().is_empty()).then(|| value.trim().to_owned()))
    }

    fn native_socket(&self) -> io::Result<PathBuf> {
        // Use the actual system job, not a guessed launchd directory prefix.
        let job = format!("gui/{}/com.openssh.ssh-agent", unsafe { libc::getuid() });
        let output = Command::new("/bin/launchctl")
            .args(["print", &job])
            .output()?;
        if !output.status.success() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "The macOS SSH agent is not registered. Enable com.openssh.ssh-agent before configuring Keyringd.",
            ));
        }
        let description = String::from_utf8(output.stdout).map_err(io::Error::other)?;
        let native = description
            .lines()
            .filter_map(|line| line.trim().strip_prefix("path = "))
            .map(PathBuf::from)
            .find(|path| path.file_name().is_some_and(|name| name == "Listeners"))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "The macOS SSH agent socket is not ready.",
                )
            })?;
        Ok(native)
    }
}
