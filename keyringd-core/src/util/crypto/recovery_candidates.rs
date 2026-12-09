use keyringd_ssh_agent_protocol::SshEllipticCurve;

use super::{RecoveryError, ec_key_recovery};

/// Public-key candidates bound to the curve used to recover them.
pub(crate) struct RecoveryCandidates {
    curve: SshEllipticCurve,
    keys: Vec<Vec<u8>>,
}

impl RecoveryCandidates {
    pub(crate) fn from_signature(
        curve: SshEllipticCurve,
        signed_data: &[u8],
        signature_der: &[u8],
    ) -> Result<Self, RecoveryError> {
        let keys = ec_key_recovery::candidates(curve, signed_data, signature_der)?;
        Ok(Self { curve, keys })
    }

    pub(crate) fn identify(
        &self,
        signed_data: &[u8],
        signature_der: &[u8],
    ) -> Result<Vec<u8>, RecoveryError> {
        ec_key_recovery::identify(self.curve, &self.keys, signed_data, signature_der)
    }
}
