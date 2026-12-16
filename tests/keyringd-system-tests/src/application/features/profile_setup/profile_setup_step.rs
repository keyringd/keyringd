#[derive(Clone, Copy, Debug)]
pub enum ProfileSetupStep {
    DeviceSettings,
    CreatePasskey,
    FindPasskey,
    RecoverPasskeyPublicKey,
    AuthorizeNewDevice,
    AuthorizeRecoveredDevice,
    Completed,
}

impl ProfileSetupStep {
    pub fn title(self) -> &'static str {
        match self {
            Self::DeviceSettings => "Set up your Device Key",
            Self::CreatePasskey => "Create Passkey",
            Self::FindPasskey => "Find Passkey",
            Self::RecoverPasskeyPublicKey => "Verify Passkey",
            Self::AuthorizeNewDevice => "Approve this computer",
            Self::AuthorizeRecoveredDevice => "Approve this computer",
            Self::Completed => "SSH Profile Created",
        }
    }
}
