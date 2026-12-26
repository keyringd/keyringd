/// Why PIV enrollment is waiting for a usable USB key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PivWaitReason {
    NotConnected,
    Multiple,
    Disabled,
    Unsupported,
    Unavailable,
}
