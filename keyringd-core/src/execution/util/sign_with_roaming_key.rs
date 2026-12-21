use crate::application::ApplicationError;
use crate::execution::ExecutionScope;
use crate::model::roaming_key::RoamingKey;
use crate::service::{PasskeyService, PivService};
use crate::signing::fido::PasskeyAssertionProvider;
use keyringd_ssh_agent_protocol::SshSignature;
use std::sync::Arc;

pub(in crate::execution) async fn sign_with_roaming_key<F: PasskeyService>(
    provider: &mut PasskeyAssertionProvider<'_, F>,
    piv: Option<&Arc<dyn PivService>>,
    key: &RoamingKey,
    message: &[u8],
    write_attestation: bool,
) -> Result<SshSignature, ApplicationError> {
    match key {
        RoamingKey::Passkey(key) if write_attestation => {
            provider
                .sign_ssh_and_try_write_attestation(key, message)
                .await
        }
        RoamingKey::Passkey(key) => provider.sign_ssh(key, message).await,
        RoamingKey::Piv(key) => {
            let service = piv
                .ok_or_else(|| ApplicationError::Piv("PIV service unavailable".into()))?
                .clone();
            let key = key.clone();
            let message = message.to_vec();
            ExecutionScope::spawn_blocking(move || {
                let signature = service
                    .sign(&key, &message)
                    .map_err(ApplicationError::Piv)?;
                key.verify(&message, &signature)
                    .map_err(|err| ApplicationError::InvalidAuthenticatorResponse(err.into()))
            })
            .await
            .map_err(|err| ApplicationError::Piv(err.into()))?
        }
    }
}
