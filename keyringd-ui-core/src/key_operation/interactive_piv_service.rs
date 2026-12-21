use keyringd_core::{model::roaming_key::PivKey, service::PivService};
use keyringd_piv::{PivDevice, PivPin};

/// Connects an explicitly selected YubiKey and its PIN prompt to the application.
pub struct InteractivePivService<F> {
    yubikey: PivDevice,
    prompt_pin: F,
}

impl<F: Fn() -> anyhow::Result<PivPin>> InteractivePivService<F> {
    pub fn new(yubikey: PivDevice, prompt_pin: F) -> Self {
        Self {
            yubikey,
            prompt_pin,
        }
    }
}

impl<F> PivService for InteractivePivService<F>
where
    F: Fn() -> anyhow::Result<PivPin> + Send + Sync,
{
    fn sign(
        &self,
        key: &PivKey,
        message: &[u8],
    ) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
        self.yubikey
            .use_session(|session| session.sign(key.piv_public_key(), message, &self.prompt_pin))
            .map_err(Into::into)
    }
}
