use super::{PasskeyCredentialSelectionInteraction, ProfileSetupWindowEvent};
use crate::{
    ComponentModel,
    key_operation::{
        KeyOperationCommand, KeyOperationCoordinator, KeyOperationEvent, KeyOperationState,
    },
    pin_prompt_window::PinPromptCommand,
    runtime::{UiEventReceiver, UiEventSender},
};
use keyringd_core::application::ApplicationError;
use keyringd_core::application::PasskeyCredentialCandidate;
use keyringd_core::application::RoamingKeyChoice;
use keyringd_core::application::{
    ActionId, DeviceKeySetupConfig, ProfileSetupInteractionHandler, ProfileSetupProgress,
};
use keyringd_core::model::roaming_key::CredentialId;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

/// UI-side interaction and cancellation state for one ongoing profile setup.
pub struct ProfileSetupSession {
    events: UiEventSender<ProfileSetupWindowEvent>,
    operation: ProfileSetupOperation,
    cancellation: CancellationToken,
    authentication: Mutex<Authentication>,
    piv_key_selection: Mutex<Option<tokio::sync::oneshot::Sender<usize>>>,
    device_config: Mutex<Option<tokio::sync::oneshot::Sender<DeviceKeySetupConfig>>>,
}

enum ProfileSetupOperation {
    Create,
    Recover(PasskeyCredentialSelectionInteraction),
}

#[derive(Default)]
struct Authentication {
    state: KeyOperationState,
    pin: Option<PendingPin>,
}
struct PendingPin {
    span: tracing::Span,
    id: crate::key_operation::KeyInteractionId,
    response: tokio::sync::oneshot::Sender<Option<String>>,
}
impl Authentication {
    fn cancel_pin(&mut self) {
        if let Some(pin) = self.pin.take() {
            let _ = pin.response.send(None);
        }
    }
}

impl ProfileSetupSession {
    pub async fn setup_profile<D, F, P>(
        &self,
        application: &keyringd_core::application::KeyringdApplication<D, F, P>,
        context: &D::OperationContext,
        request: keyringd_core::application::ProfileSetupRequest,
    ) -> Result<keyringd_core::model::Profile, keyringd_core::application::ProfileSetupFailure>
    where
        D: keyringd_core::service::DeviceKeyService + 'static,
        F: keyringd_core::service::PasskeyService + 'static,
        P: keyringd_core::service::PivService + keyringd_core::service::PivSetupService + 'static,
    {
        application
            .setup_profile(context, &self.cancellation, request, self)
            .await
    }

    pub fn answer_piv_key(&self, index: usize) {
        if let Some(send) = self.piv_key_selection.lock().unwrap().take() {
            let _ = send.send(index);
        }
    }
    pub fn answer_device_config(&self, config: DeviceKeySetupConfig) {
        if let Some(response) = self.device_config.lock().unwrap().take() {
            let _ = response.send(config);
        }
    }

    pub fn log_failure(failure: &keyringd_core::application::ProfileSetupFailure) {
        use keyringd_core::application::ProfileSetupFailure;
        match failure {
            ProfileSetupFailure::Failed(operation_error) => {
                operation_error.log_failure("profile setup failed")
            }
            ProfileSetupFailure::Cancelled => tracing::info!("profile setup canceled"),
            ProfileSetupFailure::PasskeyNotFound => {
                tracing::info!("profile setup did not find the Passkey")
            }
        }
    }

    pub fn new(
        choice: RoamingKeyChoice,
        cancellation: CancellationToken,
        events: UiEventSender<ProfileSetupWindowEvent>,
    ) -> Self {
        Self {
            events,
            cancellation: cancellation.clone(),
            device_config: Mutex::new(None),
            piv_key_selection: Mutex::new(None),
            authentication: Mutex::new(Authentication::default()),
            operation: match choice {
                RoamingKeyChoice::CreateNew => ProfileSetupOperation::Create,
                RoamingKeyChoice::Existing => ProfileSetupOperation::Recover(
                    PasskeyCredentialSelectionInteraction::new(cancellation),
                ),
            },
        }
    }

    pub fn cancel(&self) {
        self.cancellation.cancel();
        self.device_config.lock().unwrap().take();
        self.piv_key_selection.lock().unwrap().take();
        self.authentication.lock().unwrap().cancel_pin();
    }

    pub fn answer_pin(
        &self,
        request_id: crate::key_operation::KeyInteractionId,
        command: PinPromptCommand,
    ) {
        let mut authentication = self.authentication.lock().unwrap();
        if self.cancellation.is_cancelled()
            || !authentication
                .pin
                .as_ref()
                .is_some_and(|pin| pin.id == request_id)
        {
            return;
        }
        let pin = authentication.pin.take().unwrap();
        let _entered = pin.span.enter();
        tracing::debug!("answering PIN interaction");
        let value = match command {
            PinPromptCommand::Submit(value) => Some(value),
            PinPromptCommand::Cancel | PinPromptCommand::Dismiss => None,
        };
        let _ = pin.response.send(value);
    }

    pub fn authentication_event(
        &self,
        coordinator: &KeyOperationCoordinator,
        flow: ActionId,
        source: ActionId,
        event: KeyOperationEvent,
    ) -> Option<ProfileSetupWindowEvent> {
        let span = coordinator.log_span(source, None, event.interaction_id());
        let _entered = span.enter();
        let terminal = matches!(
            &event,
            KeyOperationEvent::PromptDismissalRequested
                | KeyOperationEvent::HybridQrDismissed { .. }
        );
        if source != flow
            || ((!coordinator.accepts_input(Some(flow), source)
                || self.cancellation.is_cancelled())
                && !terminal)
        {
            event.reject();
            return None;
        }
        self.process_authentication(event)
    }

    fn process_authentication(&self, event: KeyOperationEvent) -> Option<ProfileSetupWindowEvent> {
        let mut authentication = self.authentication.lock().unwrap();
        let command = authentication.state.update(event)?;
        if matches!(
            &command,
            KeyOperationCommand::UpdateOperation { .. }
                | KeyOperationCommand::PresentHybridQr { .. }
                | KeyOperationCommand::ShowAuthenticatorPrompt { .. }
                | KeyOperationCommand::RequestPin { .. }
        ) {
            authentication.cancel_pin();
        }
        match command {
            KeyOperationCommand::RequestPin {
                request_id,
                prompt,
                response,
            } => {
                authentication.pin = Some(PendingPin {
                    span: tracing::Span::current(),
                    id: request_id,
                    response,
                });
                Some(ProfileSetupWindowEvent::PinRequested { request_id, prompt })
            }
            KeyOperationCommand::CloseOperationStatus => {
                authentication.cancel_pin();
                Some(ProfileSetupWindowEvent::KeyOperation(
                    KeyOperationCommand::CloseOperationStatus,
                ))
            }
            command => Some(ProfileSetupWindowEvent::KeyOperation(command)),
        }
    }

    pub async fn receive_authentication(
        self: Arc<Self>,
        coordinator: Arc<KeyOperationCoordinator>,
        flow: ActionId,
        mut receiver: UiEventReceiver<(ActionId, KeyOperationEvent)>,
    ) {
        while let Some((source, event)) = receiver.receive().await {
            let span = coordinator.log_span(source, None, event.interaction_id());
            let _entered = span.enter();
            if let Some(event) = self.authentication_event(&coordinator, flow, source, event) {
                self.events.send(event);
            }
        }
    }

    pub fn answer_selection(&self, result: Result<CredentialId, ApplicationError>) {
        if let ProfileSetupOperation::Recover(recovery) = &self.operation {
            recovery.answer_selection(result);
        }
    }
}

impl ProfileSetupInteractionHandler for &ProfileSetupSession {
    fn report_progress(&mut self, progress: ProfileSetupProgress) {
        {
            let mut authentication = self.authentication.lock().unwrap();
            authentication.cancel_pin();
            *authentication = Authentication::default();
        }
        self.events
            .send(ProfileSetupWindowEvent::Progressed(progress));
    }

    async fn select_credential(
        &mut self,
        candidates: Vec<PasskeyCredentialCandidate>,
    ) -> Result<CredentialId, ApplicationError> {
        self.authentication.lock().unwrap().cancel_pin();
        match &self.operation {
            ProfileSetupOperation::Recover(recovery) => {
                recovery
                    .select_credential(candidates, |candidates| {
                        self.events
                            .send(ProfileSetupWindowEvent::CredentialSelectionRequested(
                                candidates,
                            ));
                    })
                    .await
            }
            ProfileSetupOperation::Create => Err(ApplicationError::InvariantViolation(
                "credential selection requires profile recovery".into(),
            )),
        }
    }

    async fn select_piv_key(&mut self, labels: Vec<String>) -> Result<usize, ApplicationError> {
        let (send, receive) = tokio::sync::oneshot::channel();
        *self.piv_key_selection.lock().unwrap() = Some(send);
        self.events
            .send(ProfileSetupWindowEvent::PivKeySelectionRequested(labels));
        receive
            .await
            .map_err(|_| ApplicationError::OperationCanceled)
    }

    async fn configure_device_key(&mut self) -> Result<DeviceKeySetupConfig, ApplicationError> {
        let (send, receive) = tokio::sync::oneshot::channel();
        *self.device_config.lock().unwrap() = Some(send);
        self.events
            .send(ProfileSetupWindowEvent::DeviceConfigurationRequested);
        receive
            .await
            .map_err(|_| ApplicationError::OperationCanceled)
    }
}

impl Drop for ProfileSetupSession {
    fn drop(&mut self) {
        self.cancellation.cancel();
        if let Ok(authentication) = self.authentication.get_mut() {
            authentication.cancel_pin();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pin_prompt_window::SecurityKeyPinPrompt;
    use keyringd_fido_client::OperationId;

    keyringd_testkit::scenario! {
        group "ProfileSetupSession::configure_device_key" {
            case "The wizard answers the pending execution or cancels it on close" {
                async: tokio;
                timeout: std::time::Duration::from_secs(10);
                verify "publish a request before accepting the response" {
                    for cancel in [false,true] {
                        let (events, mut receiver) = UiEventSender::channel();
                        let session = ProfileSetupSession::new(RoamingKeyChoice::CreateNew, Default::default(), events);
                        let mut handler = &session;
                        let response = handler.configure_device_key();
                        let respond = async {
                            assert!(matches!(receiver.receive().await,Some(ProfileSetupWindowEvent::DeviceConfigurationRequested)));
                            if cancel {session.cancel();} else {session.answer_device_config(Default::default());}
                        };
                        let (answer,())=tokio::join!(response,respond);
                        if cancel {assert!(matches!(answer,Err(ApplicationError::OperationCanceled)));} else {assert!(answer.is_ok());}
                    }
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupSession::select_credential" {
            case "Creation never prompts for recovery selection" {
                async: tokio;
                timeout: std::time::Duration::from_secs(60);
                verify "keep the credential selector idle while creating a new Passkey" {
                    let session = ProfileSetupSession::new(RoamingKeyChoice::CreateNew, CancellationToken::new(), UiEventSender::new(|_| panic!("creation must not prompt for recovery")));
                    assert!(matches!(
                        (&session).select_credential(vec![])
                            .await,
                        Err(ApplicationError::InvariantViolation(_))
                    ));
                }
            }
        }
    }
    fn session() -> ProfileSetupSession {
        ProfileSetupSession::new(
            RoamingKeyChoice::Existing,
            CancellationToken::new(),
            UiEventSender::new(|_| {}),
        )
    }
    fn request_pin(
        session: &ProfileSetupSession,
        operation: u64,
    ) -> (
        crate::key_operation::KeyInteractionId,
        tokio::sync::oneshot::Receiver<Option<String>>,
    ) {
        let (response, receiver) = tokio::sync::oneshot::channel();
        let Some(ProfileSetupWindowEvent::PinRequested { request_id, .. }) = session
            .process_authentication(KeyOperationEvent::PinRequested {
                request_id: keyringd_fido_client::InteractionId::new(
                    keyringd_fido_client::OperationId::new(operation),
                    1,
                )
                .into(),
                prompt: SecurityKeyPinPrompt::Existing {
                    reason: "PIN".into(),
                    attempts_left: Some(3),
                },
                response,
            })
        else {
            panic!("PIN request");
        };
        (request_id, receiver)
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupSession::answer_pin" {
            case "Newer pin request rejects old answers and releases the old waiter" {
                async: tokio;
                timeout: std::time::Duration::from_secs(60);
                verify "reject the former PIN ID and release its receiver when a new request arrives" {
                    let session = session();
                    let (old, previous) = request_pin(&session, 1);
                    let (current, mut receiver) = request_pin(&session, 2);
                    assert_ne!(old, current);
                    assert_eq!(previous.await.unwrap(), None);
                    session.answer_pin(old, PinPromptCommand::Submit("old".into()));
                    assert!(matches!(
                        receiver.try_recv(),
                        Err(tokio::sync::oneshot::error::TryRecvError::Empty)
                    ));
                    session.answer_pin(current, PinPromptCommand::Submit("1234".into()));
                    assert_eq!(receiver.await.unwrap(), Some("1234".into()));
                    session.answer_pin(current, PinPromptCommand::Submit("duplicate".into()));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupSession::cancel" {
            case "Progress completion cancellation and disposal release pending pin" {
                async: tokio;
                timeout: std::time::Duration::from_secs(60);
                verify "release the PIN response channel at each terminal or advancing event" {
                    for boundary in 0..4 {
                        let session = session();
                        let (_, receiver) = request_pin(&session, 1);
                        match boundary {
                            0 => {
                                (&session).report_progress(
                                    keyringd_core::application::ProfileSetupProgress::ProvisioningDeviceKey,
                                );
                            }
                            1 => {
                                session.process_authentication(KeyOperationEvent::PromptDismissalRequested);
                            }
                            2 => session.cancel(),
                            _ => drop(session),
                        }
                        assert_eq!(receiver.await.unwrap(), None);
                    }
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupSession::cancel" {
            case "Cancelled session rejects late requests and acknowledges terminal dismissal" {
                async: tokio;
                timeout: std::time::Duration::from_secs(60);
                verify "reject post-cancellation input and still acknowledge dismissal" {
                    let (coordinator, _) = KeyOperationCoordinator::channel();
                    let action = coordinator.begin_profile_setup(RoamingKeyChoice::Existing);
                    let action_id = action.id();
                    let cancellation = action.cancellation_token();
                    let session = ProfileSetupSession::new(RoamingKeyChoice::Existing, cancellation, UiEventSender::new(|_| {}));
                    session.cancel();
                    let (response, receiver) = tokio::sync::oneshot::channel();
                    assert!(
                        session
                            .authentication_event(
                                &coordinator,
                                action_id,
                                action_id,
                                KeyOperationEvent::PinRequested {
                                    request_id: keyringd_fido_client::InteractionId::new(
                                        keyringd_fido_client::OperationId::new(1),
                                        2
                                    ).into(),
                                    prompt: SecurityKeyPinPrompt::Existing {
                                        reason: String::new(),
                                        attempts_left: None,
                                    },
                                    response,
                                }
                            )
                            .is_none()
                    );
                    assert_eq!(receiver.await.unwrap(), None);
                    let (acknowledged, completed) = tokio::sync::oneshot::channel();
                    let Some(ProfileSetupWindowEvent::KeyOperation(KeyOperationCommand::AcknowledgeStaleHybridDismissal(acknowledged))) = session.authentication_event(
                        &coordinator,
                        action_id,
                        action_id,
                        KeyOperationEvent::HybridQrDismissed {
                            prompt_id: keyringd_fido_client::InteractionId::new(OperationId::new(1), 1),
                            acknowledged,
                        },
                    )
                    else {
                        panic!("terminal dismissal must still be acknowledged");
                    };
                    acknowledged.send(()).unwrap();
                    completed.await.unwrap();
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupSession::receive_authentication" {
            case "Authentication receiver filters foreign actions and closes with its input" {
                async: tokio;
                timeout: std::time::Duration::from_secs(60);
                verify "deliver events only for the session's action and stop when the channel closes" {
                    use keyringd_fido_client::InteractionId;
                    let (coordinator, _) = KeyOperationCoordinator::channel();
                    let action = coordinator.begin_profile_setup(RoamingKeyChoice::CreateNew);
                    let action_id = action.id();
                    let cancellation = action.cancellation_token();
                    let (events, mut receiver) = UiEventSender::channel();
                    let session = Arc::new(ProfileSetupSession::new(
                        RoamingKeyChoice::CreateNew,
                        cancellation,
                        events,
                    ));
                    let (input, key_events) = UiEventSender::channel();
                    let request_id = InteractionId::new(OperationId::new(7), 2).into();
                    let (response, answer) = tokio::sync::oneshot::channel();
                    input.send((ActionId::new(99), KeyOperationEvent::PromptDismissalRequested));
                    input.send((
                        action_id,
                        KeyOperationEvent::PinRequested {
                            request_id,
                            prompt: SecurityKeyPinPrompt::Existing {
                                reason: "Unlock the security key".into(),
                                attempts_left: Some(2),
                            },
                            response,
                        },
                    ));
                    drop(input);
                    session
                        .clone()
                        .receive_authentication(coordinator, action_id, key_events)
                        .await;
                    let Some(ProfileSetupWindowEvent::PinRequested {
                        request_id: delivered,
                        prompt,
                    }) = receiver.receive().await
                    else {
                        panic!("only the current action's PIN request should be delivered");
                    };
                    assert_eq!(delivered, request_id);
                    assert_eq!(
                        prompt,
                        SecurityKeyPinPrompt::Existing {
                            reason: "Unlock the security key".into(),
                            attempts_left: Some(2),
                        }
                    );
                    session.answer_pin(delivered, PinPromptCommand::Submit("123456".into()));
                    assert_eq!(answer.await.unwrap(), Some("123456".into()));
                    drop(session);
                    assert!(receiver.receive().await.is_none());
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupSession::process_authentication" {
            case "Stale qr dismissal does not replace the newer shared presentation" {
                async: tokio;
                timeout: std::time::Duration::from_secs(60);
                verify "acknowledge the old QR ID while preserving its replacement" {
                    use crate::profile_setup_window::ProfileSetupInteractionPresentation;
                    use crate::profile_setup_window::{ProfileSetupWindowCommand, ProfileSetupWindowState};
                    use crate::profile_setup_window::ProfileSetupEvent;
                    let session = session();
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".into()).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    for sequence in 1..=2 {
                        let (presented, shown) = tokio::sync::oneshot::channel();
                        let event = session
                            .process_authentication(KeyOperationEvent::HybridQrRequested {
                                    prompt_id: keyringd_fido_client::InteractionId::new(
                                        OperationId::new(1),
                                        sequence,
                                    ),
                                    value: format!("QR{sequence}"),
                                    context: None,
                                    security_key_available: true,
                                    presented,
                                },
                            )
                            .unwrap();
                        let Some(ProfileSetupWindowCommand::Acknowledge(presented)) = state.update(event) else {
                            panic!("QR acknowledgement");
                        };
                        presented.send(()).unwrap();
                        shown.await.unwrap();
                    }
                    let (acknowledged, completed) = tokio::sync::oneshot::channel();
                    let event = session
                        .process_authentication(KeyOperationEvent::HybridQrDismissed {
                                prompt_id: keyringd_fido_client::InteractionId::new(OperationId::new(1), 1),
                                acknowledged,
                            },
                        )
                        .unwrap();
                    let Some(ProfileSetupWindowCommand::Acknowledge(acknowledged)) = state.update(event) else {
                        panic!("stale dismissal acknowledgement");
                    };
                    acknowledged.send(()).unwrap();
                    completed.await.unwrap();
                    assert!(
                        matches!(state.interaction_presentation(), ProfileSetupInteractionPresentation::HybridQr(prompt) if prompt.value == "QR2")
                    );
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupSession::process_authentication" {
            case "Native password requests keep their response through the common state" {
                async: tokio;
                timeout: std::time::Duration::from_secs(60);
                verify "forward native password input through the original response channel" {
                    use crate::profile_setup_window::{ProfileSetupWindowCommand, ProfileSetupWindowState};
                    use crate::profile_setup_window::ProfileSetupEvent;
                    let session = session();
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".into()).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    let (response, receiver) = tokio::sync::oneshot::channel();
                    let event = session
                        .process_authentication(KeyOperationEvent::DeviceKeyPasswordRequested {
                                profile_name: "Work".into(),
                                response,
                            },
                        )
                        .unwrap();
                    let Some(ProfileSetupWindowCommand::KeyOperation(
                        KeyOperationCommand::RequestDeviceKeyPassword { response, .. },
                    )) = state.update(event)
                    else {
                        panic!("native password prompt");
                    };
                    response.send(Some("password".into())).unwrap();
                    assert_eq!(receiver.await.unwrap(), Some("password".into()));
                }
            }
        }
    }
}
