use keyringd_ui_core::key_operation::{InteractiveAgentRequestHandler, KeyOperationCoordinator};
use std::path::Path;
use std::sync::Arc;

use keyringd_core::agent::KeyringdAgentRequestHandler;
use keyringd_core::application::KeyringdApplication;
use keyringd_core::service::{DeviceKeyService, PasskeyService};
use keyringd_ssh_agent_protocol::SshAgent;

use super::git_bash_socket_listener::GitBashSocketListener;

pub(crate) struct GitBashHandler;

impl GitBashHandler {
    pub(crate) async fn run<D, F, P>(
        path: &Path,
        application: Arc<KeyringdApplication<D, F, P>>,
        device_key_context: D::OperationContext,
        key_operation_coordinator: Arc<KeyOperationCoordinator>,
    ) -> std::io::Result<()>
    where
        D: DeviceKeyService + 'static,
        F: PasskeyService + 'static,
        P: keyringd_core::service::PivService + 'static,
    {
        let listener = GitBashSocketListener::bind(path).await?;
        tracing::info!(path = %path.display(), "listening for Git for Windows SSH clients");
        let handler = KeyringdAgentRequestHandler::new_with_device_key_context(
            application,
            device_key_context,
        );
        SshAgent::new(
            listener,
            InteractiveAgentRequestHandler::new(handler, key_operation_coordinator),
        )
        .start()
        .await
    }
}
