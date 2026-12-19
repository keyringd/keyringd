/// Only these non-secret, actionable diagnostics may be presented to the user.
#[derive(Debug, thiserror::Error)]
pub enum PivFailure {
    #[error("Connect a compatible USB YubiKey with PIV enabled and try again.")]
    Unavailable,
    #[error("The YubiKey was removed or replaced. Reconnect the original key.")]
    Changed,
    #[error("The PIV PIN is blocked. Contact your administrator.")]
    Blocked,
    #[error("Incorrect PIV PIN. {0} attempts remaining.")]
    Pin(u32),
    #[error(
        "Could not authenticate the PIV management key. Check the key with your administrator."
    )]
    Management,
    #[error(
        "Could not find available space for a new PIV key on this YubiKey. No key was created."
    )]
    NoSlot,
    #[error(
        "Could not confirm creation in PIV slot {0:02X}. Check the YubiKey before creating another key."
    )]
    Uncertain(u8),
    #[error(
        "A key was created in PIV slot {0:02X}, but its recovery certificate could not be confirmed. Check the slot before trying again."
    )]
    Incomplete(u8),
}
