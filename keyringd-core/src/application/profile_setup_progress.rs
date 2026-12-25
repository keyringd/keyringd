#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProfileSetupProgress {
    Starting,
    WaitingForPiv { reason: super::PivWaitReason },
    CreatingPasskey,
    DiscoveringPasskey,
    RecoveringPasskeyPublicKey,
    ProvisioningDeviceKey,
    CommittingProfile,
}
