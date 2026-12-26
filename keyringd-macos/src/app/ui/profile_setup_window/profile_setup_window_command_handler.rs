use super::ProfileSetupWindow;
use crate::app::MacOsApplication;
use dispatch2::MainThreadBound;
use keyringd_ui_core::key_operation::KeyOperationCoordinator;
use keyringd_ui_core::profile_setup_window::ProfileSetupSession;
use keyringd_ui_core::profile_setup_window::ProfileSetupWindowCommand;
use keyringd_ui_core::profile_setup_window::ProfileSetupWindowEvent;
use keyringd_ui_core::runtime::UiEventSender;
use objc2::MainThreadMarker;
use std::{
    cell::RefCell,
    sync::{Arc, Mutex, Weak},
};

#[derive(Clone)]
pub(super) struct ProfileSetupWindowCommandHandler {
    mac_os_application: Arc<MacOsApplication>,
    runtime: tokio::runtime::Handle,
    key_operation_coordinator: Arc<KeyOperationCoordinator>,
    // The event receiver must not keep its own sender alive through the session.
    session: Arc<Mutex<Weak<ProfileSetupSession>>>,
}

impl ProfileSetupWindowCommandHandler {
    pub(super) fn new(
        mac_os_application: Arc<MacOsApplication>,
        runtime: tokio::runtime::Handle,
        key_operation_coordinator: Arc<KeyOperationCoordinator>,
    ) -> Self {
        Self {
            mac_os_application,
            runtime,
            key_operation_coordinator,
            session: Arc::new(Mutex::new(Weak::new())),
        }
    }

    pub(super) fn handle(
        &self,
        command: ProfileSetupWindowCommand,
        mtm: MainThreadMarker,
        setup: Arc<MainThreadBound<RefCell<ProfileSetupWindow>>>,
    ) {
        let mac_os_application = self.mac_os_application.clone();
        let runtime = self.runtime.clone();
        let key_operation_coordinator = self.key_operation_coordinator.clone();
        match command {
            ProfileSetupWindowCommand::Start(command) => {
                let mut flow =
                    key_operation_coordinator.begin_profile_setup(command.roaming_key.choice());
                let flow_id = flow.id();
                let updates = flow.take_events();
                let cancellation = flow.cancellation_token();
                let (events, receiver) = UiEventSender::channel();
                let session = Arc::new(ProfileSetupSession::new(
                    command.roaming_key.choice(),
                    cancellation.clone(),
                    events.clone(),
                ));
                *self.session.lock().unwrap() = Arc::downgrade(&session);
                setup
                    .get(mtm)
                    .borrow_mut()
                    .bind_flow(flow_id, cancellation.drop_guard());
                let notifications = runtime.spawn(session.clone().receive_authentication(
                    key_operation_coordinator.clone(),
                    flow_id,
                    updates,
                ));
                let delivered_setup = setup.clone();
                let delivered_handler = self.clone();
                use crate::app::ui::MainThreadEventReceiverExt as _;
                receiver.spawn_on_main(&runtime, move |event, mtm| {
                    if delivered_setup.get(mtm).borrow().flow_id() != Some(flow_id) {
                        return;
                    }
                    let command = match event {
                        ProfileSetupWindowEvent::Finished(result) => {
                            if let Some(session) =
                                std::mem::take(&mut *delivered_handler.session.lock().unwrap())
                                    .upgrade()
                            {
                                session.cancel();
                            }
                            delivered_setup
                                .get(mtm)
                                .borrow_mut()
                                .finish_flow(flow_id, result)
                        }
                        event => delivered_setup.get(mtm).borrow().dispatch(event),
                    };
                    if let Some(command) = command {
                        delivered_handler.handle(command, mtm, delivered_setup.clone());
                    }
                });
                runtime.clone().spawn(async move {
                    let result = flow
                        .run(session.setup_profile(&mac_os_application, &(), command))
                        .await;

                    let _ = notifications.await;
                    let log_span = flow_id.span();
                    let _entered = log_span.enter();
                    if let Err(failure) = &result {
                        ProfileSetupSession::log_failure(failure);
                    }
                    flow_id.span().in_scope(|| {
                        events.send(ProfileSetupWindowEvent::Finished(Arc::new(result)))
                    });
                });
            }
            ProfileSetupWindowCommand::SelectRoamingKey(index) => {
                if let Some(session) = self.session.lock().unwrap().upgrade() {
                    session.answer_roaming_key_selection(index);
                }
            }
            ProfileSetupWindowCommand::ConfigureDeviceKey(config) => {
                if let Some(session) = self.session.lock().unwrap().upgrade() {
                    session.answer_device_config(config);
                }
            }
            ProfileSetupWindowCommand::UseUsb(operation_id) => {
                let activated = setup.get(mtm).borrow().flow_id().is_some_and(|id| {
                    key_operation_coordinator
                        .fido_operations
                        .activate_usb(id, operation_id)
                });
                if !activated {
                    setup
                        .get(mtm)
                        .borrow()
                        .dispatch(ProfileSetupWindowEvent::SecurityKeyActivationRejected);
                }
            }
            ProfileSetupWindowCommand::CancelOperation => {
                if let Some(session) = self.session.lock().unwrap().upgrade() {
                    session.cancel();
                }
                if let Some(id) = setup.get(mtm).borrow().flow_id() {
                    key_operation_coordinator.cancel_action(id);
                }
            }
            ProfileSetupWindowCommand::CloseWindow => setup.get(mtm).borrow().hide(),
            ProfileSetupWindowCommand::OpenTrustEntries(id) => {
                setup.get(mtm).borrow().show_trust_entries(id)
            }
            ProfileSetupWindowCommand::RespondPin {
                request_id,
                command,
            } => {
                if let Some(session) = self.session.lock().unwrap().upgrade() {
                    session.answer_pin(request_id, command);
                }
            }
            ProfileSetupWindowCommand::Acknowledge(acknowledged) => {
                let _ = acknowledged.send(());
            }
            ProfileSetupWindowCommand::KeyOperation(command) => {
                use keyringd_ui_core::key_operation::KeyOperationCommand;
                match command {
                    KeyOperationCommand::CloseOperationStatus => {}
                    KeyOperationCommand::RejectStalePin(response) => {
                        let _ = response.send(None);
                    }
                    KeyOperationCommand::AnswerPin { value, response }
                    | KeyOperationCommand::AnswerDeviceKeyPassword { value, response } => {
                        let _ = response.send(value);
                    }
                    KeyOperationCommand::AnswerDeviceKeyPasswordChange { value, response } => {
                        let _ = response.send(value);
                    }
                    _ => tracing::error!("unexpected app-managed authentication prompt on macOS"),
                }
            }
            ProfileSetupWindowCommand::OperationSettled { close_window: true } => {
                setup.get(mtm).borrow().hide()
            }
            ProfileSetupWindowCommand::OperationSettled {
                close_window: false,
            } => {}
        }
    }
}
