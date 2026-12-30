use keyringd_ui_core::key_operation::{InteractivePasskeyService, InteractivePivService};
use std::sync::Arc;

use keyringd_core::application::KeyringdApplication;
use keyringd_fido_client::FidoClient;

use super::handler::UnixSocketHandler;
use super::mac_os_desktop::MacOsDesktop;
use crate::system::device_key::MacOsDeviceKeyService;
use keyringd_core::persistence::FileProfileRepository;
use keyringd_ui_core::key_operation::KeyOperationCoordinator;

pub(crate) struct MacOsEntryPoint;

impl MacOsEntryPoint {
    pub(crate) fn run() -> anyhow::Result<()> {
        let home =
            dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Home directory is unavailable"))?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        let data_dir = home.join("Library/Application Support/keyringd");
        let unix_socket_handler = {
            let _guard = runtime.enter();
            UnixSocketHandler::bind(&data_dir.join("agent.sock"))
        };
        let unix_socket_handler = match unix_socket_handler {
            Ok(unix_socket_handler) => unix_socket_handler,
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
                return super::finder_launch::open(&home);
            }
            Err(error) => return Err(error.into()),
        };
        crate::system::MacOsLoginItem::register()?;
        let (key_operation_coordinator, events) = KeyOperationCoordinator::channel();
        let profile_repository = Arc::new(FileProfileRepository::new(Arc::new(
            crate::system::persistence::MacOsAtomicFile::new(&data_dir.join("profiles.json")),
        )));
        let setting_store = Arc::new(keyringd_core::application::SettingStore::new(Arc::new(
            keyringd_core::persistence::FileSettingRepository::new(Arc::new(
                crate::system::persistence::MacOsAtomicFile::new(&data_dir.join("setting.json")),
            )),
        ))?);
        let device_key_service = MacOsDeviceKeyService::new();
        let passkey_service = Arc::new(InteractivePasskeyService::new(
            FidoClient::new(key_operation_coordinator.clone())
                .with_usb_backend(keyringd_fido_client::backend::UsbBackend::Hid(
                    std::sync::Arc::new(keyringd_fido_client::usb::HidApiBackend),
                ))
                .with_hybrid_connector(
                    keyringd_fido_client::backend::SystemHybridChannelConnector::default(),
                ),
            key_operation_coordinator.clone(),
        ));
        #[cfg(feature = "test-support")]
        let device_key_service: crate::app::MacOsDeviceKeyBackend = device_key_service.into();
        #[cfg(feature = "test-support")]
        let passkey_service: crate::app::MacOsPasskeyBackend = passkey_service.into();
        let mac_os_application = KeyringdApplication::new(
            device_key_service,
            passkey_service,
            profile_repository,
            InteractivePivService::new(
                keyringd_piv::SystemPivClient,
                key_operation_coordinator.clone(),
            ),
        )?;
        let mac_os_open_ssh_service = crate::system::open_ssh::MacOsOpenSshService::new(
            &home,
            unix_socket_handler.path(),
            crate::system::open_ssh::LaunchctlSshAgentSocketProvider,
            None,
        );
        MacOsDesktop::new(
            runtime,
            key_operation_coordinator,
            mac_os_application,
            events,
            unix_socket_handler,
            home,
            setting_store,
        )
        .run(mac_os_open_ssh_service)
    }
}
