/// Identifies an authenticator prompt across PIN and hybrid UI callbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyInteractionId {
    Fido(keyringd_fido_client::InteractionId),
    Piv(keyringd_piv::InteractionId),
}

impl From<keyringd_fido_client::InteractionId> for KeyInteractionId {
    fn from(id: keyringd_fido_client::InteractionId) -> Self {
        Self::Fido(id)
    }
}

impl From<keyringd_piv::InteractionId> for KeyInteractionId {
    fn from(id: keyringd_piv::InteractionId) -> Self {
        Self::Piv(id)
    }
}
