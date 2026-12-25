use crate::application::PivWaitReason;
use keyringd_piv::PivPublicKey;

/// Only Waiting permits another attempt without a new user request.
pub enum PivKeyCreationResult {
    Created(PivPublicKey),
    Waiting(PivWaitReason),
}
