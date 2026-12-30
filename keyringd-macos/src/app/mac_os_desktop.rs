use super::StandaloneKeyOperationPrompts;
use crate::app::ui::MainThreadEventReceiverExt as _;
use keyringd_core::application::ActionId;
use std::cell::RefCell;
use std::sync::Arc;

use dispatch2::{DispatchQueue, MainThreadBound};
use keyringd_ui_core::runtime::{UiEventSender, UiEventTarget};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSApplication};
use objc2_foundation::NSString;

use super::handler::UnixSocketHandler;
use super::ui::UiEventReceiver;
use super::ui::menu_bar::MenuBarComponent;
use super::ui::profile_setup_window::ProfileSetupWindow;
use crate::app::MacOsApplication;
use crate::app::ui::AppShell;
use crate::app::ui::profile_list_item::ProfileListItemEvent;
use crate::app::ui::profiles_window::ProfilesWindow;
use crate::app::ui::profiles_window::ProfilesWindowCommandHandler;
use crate::app::ui::profiles_window::ProfilesWindowEvent;
use crate::app::ui::ssh_client_configuration_window::SshClientConfigurationEvent;
use crate::app::ui::ssh_client_configuration_window::SshClientConfigurationWindow;
use keyringd_ui_core::app_menu::{AppMenuEvent, AppMenuLifecycleEvent};
use keyringd_ui_core::key_operation::{KeyOperationCoordinator, KeyOperationEvent};

pub(crate) struct MacOsDesktop {
    runtime: tokio::runtime::Runtime,
    key_operation_coordinator: Arc<KeyOperationCoordinator>,
    mac_os_application: Arc<MacOsApplication>,
    events: UiEventReceiver<(ActionId, KeyOperationEvent)>,
    unix_socket_handler: UnixSocketHandler,
    home: std::path::PathBuf,
    setting_store: Arc<keyringd_core::application::SettingStore>,
}

impl MacOsDesktop {
    pub(crate) fn new(
        runtime: tokio::runtime::Runtime,
        key_operation_coordinator: Arc<KeyOperationCoordinator>,
        mac_os_application: Arc<MacOsApplication>,
        events: UiEventReceiver<(ActionId, KeyOperationEvent)>,
        unix_socket_handler: UnixSocketHandler,
        home: std::path::PathBuf,
        setting_store: Arc<keyringd_core::application::SettingStore>,
    ) -> Self {
        Self {
            runtime,
            key_operation_coordinator,
            mac_os_application,
            events,
            unix_socket_handler,
            home,
            setting_store,
        }
    }

    pub(crate) fn run(
        self,
        mac_os_open_ssh_service: crate::system::open_ssh::MacOsOpenSshService,
    ) -> anyhow::Result<()> {
        let mtm = MainThreadMarker::new()
            .ok_or_else(|| anyhow::anyhow!("AppKit must run on the main thread"))?;
        let ns_application = NSApplication::sharedApplication(mtm);
        let (initial_profiles, mut profile_changes) = UiEventReceiver::from_tokio_watch(
            self.runtime.handle(),
            self.mac_os_application.subscribe_profile_changes(),
        );

        let (menu_component, menu_events) = MenuBarComponent::mount(initial_profiles.clone(), mtm)?;
        let configure_ssh = UiEventTarget::from_sender(menu_component.events()).map(|()| {
            AppMenuLifecycleEvent::ActionRequested(AppMenuEvent::ShowSshClientConfiguration)
        });
        let (profiles_component, mut profile_events) =
            ProfilesWindow::new(initial_profiles, configure_ssh, mtm);
        let profiles_window = Arc::new(MainThreadBound::new(RefCell::new(profiles_component), mtm));
        let shell = Arc::new(MainThreadBound::new(
            AppShell::install(
                mtm,
                &self.home,
                menu_component.events(),
                self.unix_socket_handler.path(),
            ),
            mtm,
        ));
        let setup_window = ProfileSetupWindow::new(
            self.runtime.handle().clone(),
            Arc::clone(&self.mac_os_application),
            Arc::clone(&self.key_operation_coordinator),
            mtm,
        );
        let menu_bar = Arc::new(MainThreadBound::new(RefCell::new(menu_component), mtm));
        let mac_os_open_ssh_service = Arc::new(mac_os_open_ssh_service);
        let ssh_agent_selection_manager = Arc::new(super::SshAgentSelectionManager::new(
            Arc::clone(&self.setting_store),
            Arc::clone(&mac_os_open_ssh_service),
        ));
        let (ssh_client_configuration_window, ssh_client_configuration_window_events) =
            SshClientConfigurationWindow::new(
                Arc::clone(&ssh_agent_selection_manager),
                self.runtime.handle().clone(),
                mtm,
            );
        let ssh_client_configuration_window =
            Arc::new(MainThreadBound::new(ssh_client_configuration_window, mtm));
        self.runtime.spawn(async move {
            loop {
                match ssh_agent_selection_manager.reconcile() {
                    Ok(()) => break,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    }
                    Err(error) => {
                        tracing::error!(%error, "could not apply the saved SSH agent selection");
                        DispatchQueue::main().exec_async(move || {
                            let mtm = MainThreadMarker::new().expect("AppKit main queue");
                            let alert = NSAlert::new(mtm);
                            alert.setMessageText(&NSString::from_str(
                                "SSH client configuration could not be applied",
                            ));
                            alert.setInformativeText(&NSString::from_str(&error.to_string()));
                            alert.runModal();
                        });
                        break;
                    }
                }
            }
        });
        let ssh_client_configuration_window_for_events =
            Arc::clone(&ssh_client_configuration_window);
        ssh_client_configuration_window_events.spawn_on_main(
            self.runtime.handle(),
            move |event, mtm| {
                ssh_client_configuration_window_for_events
                    .get(mtm)
                    .dispatch(event, mtm);
            },
        );
        let (profiles_events, profiles_event_receiver) = UiEventSender::channel();
        let profiles_parent = profiles_window.get(mtm).borrow().window_handle();
        let profiles_command_handler = Arc::new(MainThreadBound::new(
            RefCell::new(ProfilesWindowCommandHandler::new(
                Arc::clone(&self.mac_os_application),
                self.runtime.handle().clone(),
                mac_os_open_ssh_service,
                profiles_parent,
                Arc::clone(&setup_window),
                shell.get(mtm).clone(),
                profiles_events.clone(),
                Arc::clone(&self.key_operation_coordinator),
                mtm,
            )),
            mtm,
        ));
        let profiles_command_handler_for_events = Arc::clone(&profiles_command_handler);
        let profiles_window_for_events = Arc::clone(&profiles_window);
        let mac_os_application_for_profile_events = Arc::clone(&self.mac_os_application);
        profiles_event_receiver.spawn_on_main(self.runtime.handle(), move |event, mtm| {
            let event = match event {
                ProfilesWindowEvent::ProfilesChanged(_) => ProfilesWindowEvent::ProfilesChanged(
                    mac_os_application_for_profile_events.profiles(),
                ),
                event => event,
            };
            if matches!(event, ProfilesWindowEvent::MutationFinished { .. }) {
                profiles_window_for_events.get(mtm).borrow_mut().dispatch(
                    ProfilesWindowEvent::ProfilesChanged(
                        mac_os_application_for_profile_events.profiles(),
                    ),
                    mtm,
                );
            }
            if let Some(command) = profiles_window_for_events
                .get(mtm)
                .borrow_mut()
                .dispatch(event, mtm)
            {
                profiles_command_handler_for_events
                    .get(mtm)
                    .borrow_mut()
                    .handle(command, mtm);
            }
        });

        let (standalone_prompts, prompt_inputs) = StandaloneKeyOperationPrompts::new(
            mtm,
            Arc::clone(&self.key_operation_coordinator),
            shell.get(mtm).clone(),
        );
        let prompts = Arc::new(MainThreadBound::new(RefCell::new(standalone_prompts), mtm));
        let prompts_for_inputs = Arc::downgrade(&prompts);
        prompt_inputs.spawn_on_main(self.runtime.handle(), move |(flow_id, event), mtm| {
            let Some(prompts_for_inputs) = prompts_for_inputs.upgrade() else {
                event.reject();
                return;
            };
            prompts_for_inputs
                .get(mtm)
                .borrow_mut()
                .dispatch_input(flow_id, event);
        });
        let prompts_for_events = Arc::clone(&prompts);
        self.events
            .spawn_on_main(self.runtime.handle(), move |(flow_id, event), mtm| {
                prompts_for_events
                    .get(mtm)
                    .borrow_mut()
                    .dispatch(flow_id, event);
            });
        let menu_for_signal = Arc::clone(&menu_bar);
        self.runtime.spawn(async move {
            let mut terminate =
                match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                    Ok(signal) => signal,
                    Err(error) => {
                        tracing::error!(%error, "could not install SIGTERM handler");
                        return;
                    }
                };
            let mut interrupt =
                match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()) {
                    Ok(signal) => signal,
                    Err(error) => {
                        tracing::error!(%error, "could not install SIGINT handler");
                        return;
                    }
                };
            tokio::select! {
                _ = terminate.recv() => {}
                _ = interrupt.recv() => {}
            }
            DispatchQueue::main().exec_async(move || {
                let mtm = MainThreadMarker::new()
                    .expect("the callback should run on the AppKit thread because it was dispatched to the GCD main queue");
                menu_for_signal.get(mtm).borrow_mut().stop(mtm);
                NSApplication::sharedApplication(mtm).terminate(None);
            });
        });
        let profiles_for_menu = Arc::clone(&profiles_window);
        let profiles_events_for_menu = profiles_events.clone();
        let ssh_client_configuration_window_for_menu = Arc::clone(&ssh_client_configuration_window);
        let shell_for_menu = Arc::clone(&shell);
        let menu_for_actions = Arc::clone(&menu_bar);
        menu_events.spawn_on_main(self.runtime.handle(), move |event, mtm| {
            let Some(event) = menu_for_actions.get(mtm).borrow_mut().dispatch(event, mtm) else {
                return;
            };
            match event {
                event @ (AppMenuEvent::OpenProfiles | AppMenuEvent::AddProfile) => {
                    let window = profiles_for_menu.get(mtm).borrow().window_handle();
                    if !window.isVisible() {
                        profiles_events_for_menu.send(ProfilesWindowEvent::Opened);
                    }
                    shell_for_menu.get(mtm).present(&window);
                    if matches!(event, AppMenuEvent::AddProfile) {
                        profiles_events_for_menu.send(ProfilesWindowEvent::AddRequested);
                    }
                }
                AppMenuEvent::ShowAbout => {
                    shell_for_menu.get(mtm).show_about();
                }
                AppMenuEvent::ShowSshClientConfiguration => {
                    shell_for_menu.get(mtm).activate_for_window();
                    ssh_client_configuration_window_for_menu
                        .get(mtm)
                        .dispatch(SshClientConfigurationEvent::OpenRequested, mtm);
                }
                AppMenuEvent::SetProfileEnabled { id, enabled } => {
                    profiles_events_for_menu.send(ProfilesWindowEvent::ProfileAction(Box::new(
                        ProfileListItemEvent::SetEnabled { id, enabled },
                    )));
                }
                AppMenuEvent::ShowProfileDetails(id) => {
                    profiles_events_for_menu.send(ProfilesWindowEvent::ProfileAction(Box::new(
                        ProfileListItemEvent::ShowDetails(id),
                    )));
                }
                AppMenuEvent::ShowTrustEntries(id) => {
                    profiles_events_for_menu.send(ProfilesWindowEvent::ProfileAction(Box::new(
                        ProfileListItemEvent::ShowTrustEntries(id),
                    )));
                }
                AppMenuEvent::TestConnection(id) => {
                    let window = profiles_for_menu.get(mtm).borrow().window_handle();
                    shell_for_menu.get(mtm).present(&window);
                    profiles_events_for_menu.send(ProfilesWindowEvent::ProfileAction(Box::new(
                        ProfileListItemEvent::TestConnection(id),
                    )));
                }
                AppMenuEvent::Quit => {
                    NSApplication::sharedApplication(mtm).terminate(None);
                }
            }
        });
        let profiles_events_for_window = profiles_events.clone();
        self.runtime.spawn(async move {
            while let Some(event) = profile_events.receive().await {
                profiles_events_for_window.send(event);
            }
        });
        let profiles_events_for_changes = profiles_events.clone();
        let menu_for_changes = Arc::clone(&menu_bar);
        self.runtime.spawn(async move {
            while let Some(values) = profile_changes.receive().await {
                let menu_values = values.clone();
                let menu = Arc::clone(&menu_for_changes);
                let profiles_events = profiles_events_for_changes.clone();
                DispatchQueue::main().exec_async(move || {
                    let mtm = MainThreadMarker::new()
                        .expect("the callback should run on the AppKit thread because it was dispatched to the GCD main queue");
                    profiles_events.send(ProfilesWindowEvent::ProfilesChanged(values));
                    menu.get(mtm).borrow_mut().dispatch(AppMenuLifecycleEvent::ProfilesChanged(menu_values), mtm);
                });
            }
            DispatchQueue::main().exec_async(move || {
                let mtm = MainThreadMarker::new()
                    .expect("the callback should run on the AppKit thread because it was dispatched to the GCD main queue");
                menu_for_changes.get(mtm).borrow_mut().stop(mtm);
                let alert = NSAlert::new(mtm);
                alert.setMessageText(&NSString::from_str("Profile updates stopped"));
                alert.setInformativeText(&NSString::from_str(
                    "The profile settings source closed unexpectedly and Keyringd must quit.",
                ));
                alert.runModal();
                NSApplication::sharedApplication(mtm).terminate(None);
            });
        });
        let menu_for_agent = Arc::clone(&menu_bar);
        let key_operation_coordinator_for_agent = self.key_operation_coordinator.clone();
        let mac_os_application = self.mac_os_application;
        self.runtime.spawn(async move {
            if let Err(error) = self.unix_socket_handler.run(mac_os_application, key_operation_coordinator_for_agent).await {
                keyringd_core::util::FailureDiagnostics::record_error("SSH Agent listener task", &error);
                DispatchQueue::main().exec_async(move || {
                    let mtm = MainThreadMarker::new()
                        .expect("the callback should run on the AppKit thread because it was dispatched to the GCD main queue");
                    menu_for_agent.get(mtm).borrow_mut().stop(mtm);
                    let alert = NSAlert::new(mtm);
                    alert.setMessageText(&NSString::from_str("SSH Agent stopped"));
                    alert.setInformativeText(&NSString::from_str(
                        "The SSH Agent stopped and Keyringd must quit. Restart the app before trying to connect again.",
                    ));
                    alert.runModal();
                    NSApplication::sharedApplication(mtm).terminate(None);
                });
            }
        });
        let menu_for_shutdown = Arc::clone(&menu_bar);
        let _application_lifetime = (
            self.runtime,
            self.key_operation_coordinator,
            prompts,
            profiles_command_handler,
            ssh_client_configuration_window,
            profiles_window,
            menu_bar,
            setup_window,
            shell,
        );
        ns_application.run();
        menu_for_shutdown.get(mtm).borrow_mut().stop(mtm);
        Ok(())
    }
}
