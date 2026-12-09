pub(super) struct TestCredential {
    pub signing_key: TestCredentialSigningKey,
    pub relying_party_id: String,
    pub user_handle: Vec<u8>,
    pub user_name: Option<String>,
    pub user_display_name: Option<String>,
}

pub(super) enum TestCredentialSigningKey {
    P256(p256::ecdsa::SigningKey),
    P384(p384::ecdsa::SigningKey),
}
