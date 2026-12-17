use super::PasskeyTransport;
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

/// A PIV key is never created by falling back from a failed Passkey operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoamingKeyMethod {
    Passkey {
        transport: PasskeyTransport,
        signature_algorithm: SshSignatureAlgorithm,
    },
    CreatePiv {
        p384: bool,
    },
    /// Offer existing PIV records and an explicit USB Passkey search.
    DiscoverUsb,
}
