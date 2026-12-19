#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProfileSetupProgress {
    Starting,
    WaitingForPiv { multiple: bool },
    CreatingPiv,
    CreatingPasskey,
    DiscoveringPasskey,
    RecoveringPasskeyPublicKey,
    ProvisioningDeviceKey,
    CommittingProfile,
}
