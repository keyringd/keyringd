use super::*;

pub(crate) type WindowsApplication = keyringd_core::application::KeyringdApplication<
    WindowsDeviceKeyBackend,
    WindowsPasskeyBackend,
    keyringd_ui_core::key_operation::InteractivePivService,
>;
