use std::{io, path::PathBuf};

pub(crate) trait SshAgentSocketProvider: Send + Sync {
    /// Socket owned by the system SSH agent, even when another agent is selected.
    fn native_socket(&self) -> io::Result<PathBuf>;

    /// SSH_AUTH_SOCK published for the current login session.
    fn selected_socket(&self) -> io::Result<Option<String>>;
}
