use keyringd_fido::webauthn::CoseAlgorithmIdentifier;

/// Algorithms that the client can create and select through its backends.
pub(super) const SUPPORTED_CREDENTIAL_ALGORITHMS: &[CoseAlgorithmIdentifier] = &[
    CoseAlgorithmIdentifier::ES256,
    CoseAlgorithmIdentifier::ES384,
];
