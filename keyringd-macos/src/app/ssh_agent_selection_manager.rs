use std::io;
use std::sync::{Arc, Mutex, MutexGuard};

use keyringd_core::{application::SettingStore, service::OpenSshService};

use super::ssh_agent_selection::SshAgentSelection;
use crate::system::open_ssh::MacOsOpenSshService;

const SELECTION_KEY: &str = "macos.sshAgentSelection";

/// Coordinates the persisted choice and its application to the current session.
pub(crate) struct SshAgentSelectionManager {
    setting_store: Arc<SettingStore>,
    mac_os_open_ssh_service: Arc<MacOsOpenSshService>,
    operation: Mutex<()>,
}

impl SshAgentSelectionManager {
    pub(crate) fn new(
        setting_store: Arc<SettingStore>,
        mac_os_open_ssh_service: Arc<MacOsOpenSshService>,
    ) -> Self {
        Self {
            setting_store,
            mac_os_open_ssh_service,
            operation: Mutex::new(()),
        }
    }

    pub(crate) fn has_managed_agent_configuration(&self) -> io::Result<bool> {
        self.mac_os_open_ssh_service
            .has_managed_agent_configuration()
    }

    pub(crate) fn configure(&self) -> io::Result<()> {
        self.select(SshAgentSelection::Keyringd)
    }

    pub(crate) fn unconfigure(&self) -> io::Result<()> {
        self.select(SshAgentSelection::System)
    }

    fn select(&self, ssh_agent_selection: SshAgentSelection) -> io::Result<()> {
        let _operation = self.lock()?;
        if ssh_agent_selection == SshAgentSelection::Keyringd {
            self.mac_os_open_ssh_service.validate_selection()?;
        }
        self.setting_store
            .set(SELECTION_KEY, &ssh_agent_selection)
            .map_err(io::Error::other)?;
        self.apply(ssh_agent_selection)
    }

    pub(crate) fn reconcile(&self) -> io::Result<()> {
        self.reconcile_with(|ssh_agent_selection| self.apply(ssh_agent_selection))
    }

    fn reconcile_with(
        &self,
        apply: impl FnOnce(SshAgentSelection) -> io::Result<()>,
    ) -> io::Result<()> {
        let _operation = self.lock()?;
        match self.setting_store.get(SELECTION_KEY)? {
            Some(ssh_agent_selection) => apply(ssh_agent_selection),
            None => Ok(()),
        }
    }

    fn apply(&self, ssh_agent_selection: SshAgentSelection) -> io::Result<()> {
        match ssh_agent_selection {
            SshAgentSelection::Keyringd => self.mac_os_open_ssh_service.configure(),
            SshAgentSelection::System => self.mac_os_open_ssh_service.unconfigure(),
        }
    }

    fn lock(&self) -> io::Result<MutexGuard<'_, ()>> {
        self.operation
            .lock()
            .map_err(|_| io::Error::other("SSH agent selection lock was poisoned"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::persistence::MacOsAtomicFile;
    use keyringd_core::persistence::FileSettingRepository;
    use std::path::Path;

    fn open(directory: &Path) -> SshAgentSelectionManager {
        SshAgentSelectionManager::new(
            Arc::new(
                SettingStore::new(Arc::new(FileSettingRepository::new(Arc::new(
                    MacOsAtomicFile::new(&directory.join("setting.json")),
                ))))
                .unwrap(),
            ),
            Arc::new(MacOsOpenSshService::new(
                directory,
                &directory.join("agent.sock"),
                crate::system::open_ssh::LaunchctlSshAgentSocketProvider,
                None,
            )),
        )
    }

    #[test]
    fn startup_reloads_each_saved_choice_without_touching_other_data() {
        for ssh_agent_selection in [SshAgentSelection::Keyringd, SshAgentSelection::System] {
            let directory = tempfile::tempdir().unwrap();
            let initial_ssh_agent_selection_manager = open(directory.path());
            initial_ssh_agent_selection_manager
                .setting_store
                .set("another.key", &42)
                .unwrap();
            initial_ssh_agent_selection_manager
                .setting_store
                .set(SELECTION_KEY, &ssh_agent_selection)
                .unwrap();
            drop(initial_ssh_agent_selection_manager);
            let restarted_ssh_agent_selection_manager = open(directory.path());
            let applied = std::cell::Cell::new(None);
            restarted_ssh_agent_selection_manager
                .reconcile_with(|choice| {
                    applied.set(Some(choice));
                    Ok(())
                })
                .unwrap();
            assert_eq!(applied.get(), Some(ssh_agent_selection));
            assert_eq!(
                restarted_ssh_agent_selection_manager
                    .setting_store
                    .get::<i32>("another.key")
                    .unwrap(),
                Some(42)
            );
        }
    }

    #[test]
    fn an_absent_choice_leaves_the_session_unchanged_and_invalid_data_is_an_error() {
        let directory = tempfile::tempdir().unwrap();
        let ssh_agent_selection_manager = open(directory.path());
        ssh_agent_selection_manager
            .reconcile_with(|_| panic!("no choice was saved"))
            .unwrap();
        assert!(!directory.path().join("setting.json").exists());
        ssh_agent_selection_manager
            .setting_store
            .set(SELECTION_KEY, &true)
            .unwrap();
        let error = ssh_agent_selection_manager
            .reconcile_with(|_| panic!("invalid settings must not be applied"))
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }
}
