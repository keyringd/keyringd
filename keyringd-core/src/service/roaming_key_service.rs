use super::PasskeyService;
use super::PivService;
use crate::application::ApplicationError;
use crate::model::roaming_key::RoamingKey;
use crate::signing::fido::PasskeyAssertionProvider;
use keyringd_fido_client::{FidoClientError, FidoOperationTarget};
use keyringd_ssh_agent_protocol::SshSignature;
use std::future::Future;
use tokio_util::sync::CancellationToken;

/// Serializes Roaming Key interactions, including transport retries and UI cleanup.
pub(crate) struct RoamingKeyService<F, P> {
    passkey: F,
    piv: P,
    queue: tokio::sync::Mutex<()>,
}

impl<F: PasskeyService, P: PivService> RoamingKeyService<F, P> {
    pub(crate) fn new(passkey: F, piv: P) -> Self {
        Self {
            passkey,
            piv,
            queue: tokio::sync::Mutex::new(()),
        }
    }

    pub(crate) fn passkey(&self) -> &F {
        &self.passkey
    }

    pub(crate) fn piv(&self) -> &P {
        &self.piv
    }

    /// Sign within the current serialized operation. The caller holds the queue lock.
    pub(crate) async fn sign(
        &self,
        key: &RoamingKey,
        message: &[u8],
        fido_target: &mut FidoOperationTarget,
        write_attestation: bool,
    ) -> Result<SshSignature, ApplicationError> {
        match key {
            RoamingKey::Passkey(key) => {
                let mut provider = PasskeyAssertionProvider::new(&self.passkey, fido_target);
                if write_attestation {
                    provider
                        .sign_ssh_and_try_write_attestation(key, message)
                        .await
                } else {
                    provider.sign_ssh(key, message).await
                }
            }
            RoamingKey::Piv(key) => {
                let signature = self.piv.sign(key.piv_public_key(), message).await?;
                key.verify_and_encode(message, &signature)
                    .map_err(|err| ApplicationError::InvalidAuthenticatorResponse(err.into()))
            }
        }
    }

    pub(crate) async fn run<'a, T, E, Fut>(
        &'a self,
        operation: impl FnOnce(&'a Self) -> Fut + Send,
    ) -> Result<T, E>
    where
        Fut: Future<Output = Result<T, E>> + Send,
    {
        let _turn = self.queue.lock().await;
        operation(self).await
    }

    /// Cancels while queued. Once started, the backend owns cancellation and cleanup.
    pub(crate) async fn run_with_cancellable_wait<'a, T, E, Fut>(
        &'a self,
        cancellation: &CancellationToken,
        operation: impl FnOnce(&'a Self) -> Fut + Send,
    ) -> Result<T, E>
    where
        E: From<FidoClientError>,
        Fut: Future<Output = Result<T, E>> + Send,
    {
        let _turn = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(FidoClientError::Cancelled.into()),
            turn = self.queue.lock() => turn,
        };
        if cancellation.is_cancelled() {
            return Err(FidoClientError::Cancelled.into());
        }
        operation(self).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestPasskeyService;
    use futures_util::poll;
    use std::sync::atomic::{AtomicBool, Ordering};

    keyringd_testkit::scenario! {
        group "RoamingKeyService" {
            case "Cancels queued work without interrupting the running interaction or its cleanup" {
                why "Dropping an in-flight interaction on cancellation can skip native UI cleanup and let the next request overlap it."
                async: tokio;
                timeout: std::time::Duration::from_secs(10);
                verify "the next interaction starts only after the running interaction settles" {
                    let service = RoamingKeyService::new(TestPasskeyService::new(), crate::service::UnavailablePivService);
                    let active_cancellation = CancellationToken::new();
                    let (finish, finished) = tokio::sync::oneshot::channel();
                    let first = service.run_with_cancellable_wait(&active_cancellation, |_| async {
                        finished.await.unwrap();
                        Ok::<_, FidoClientError>(())
                    });
                    tokio::pin!(first);
                    assert!(poll!(first.as_mut()).is_pending());

                    let queued_cancellation = CancellationToken::new();
                    let entered = AtomicBool::new(false);
                    let queued = service.run_with_cancellable_wait(&queued_cancellation, |_| async {
                        entered.store(true, Ordering::SeqCst);
                        Ok::<_, FidoClientError>(())
                    });
                    tokio::pin!(queued);
                    assert!(poll!(queued.as_mut()).is_pending());
                    queued_cancellation.cancel();
                    assert!(matches!(queued.await, Err(FidoClientError::Cancelled)));
                    assert!(!entered.load(Ordering::SeqCst));

                    active_cancellation.cancel();
                    assert!(poll!(first.as_mut()).is_pending());
                    let next = service.run(|_| async { Ok::<_, FidoClientError>(()) });
                    tokio::pin!(next);
                    assert!(poll!(next.as_mut()).is_pending());
                    finish.send(()).unwrap();
                    first.await.unwrap();
                    next.await.unwrap();
                }
            }
        }
    }
}
