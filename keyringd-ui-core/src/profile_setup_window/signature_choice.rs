use super::SignatureSettings;

/// One row of the signature settings window, shared by all native views.
pub struct SignatureChoice {
    pub(super) value: SignatureSettings,
    pub label: &'static str,
    pub description: &'static str,
    pub identifier: &'static str,
}
