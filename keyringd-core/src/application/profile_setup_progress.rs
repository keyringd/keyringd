use crate::service::PivWaitReason;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProfileSetupProgress {
    Starting,
    WaitingForPiv { reason: PivWaitReason },
    CreatingPasskey,
    DiscoveringPasskey,
    RecoveringPasskeyPublicKey,
    ProvisioningDeviceKey,
    CommittingProfile,
}
