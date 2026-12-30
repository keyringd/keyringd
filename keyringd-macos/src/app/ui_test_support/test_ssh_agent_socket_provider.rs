use crate::system::open_ssh::SshAgentSocketProvider;
use std::{io, path::PathBuf};

pub(super) struct TestSshAgentSocketProvider(pub(super) PathBuf);

impl SshAgentSocketProvider for TestSshAgentSocketProvider {
    fn native_socket(&self) -> io::Result<PathBuf> {
        Ok(self.0.clone())
    }

    fn selected_socket(&self) -> io::Result<Option<String>> {
        Ok(Some(self.0.display().to_string()))
    }
}
