use super::{CompletionPage, PasskeyNotFoundPage, PasskeySelectionPage, ProfileFormPage};
use crate::app::ui::profile_setup_interaction::ProfileSetupInteractionPage;
use gtk4::glib::object::{Cast, ObjectExt};
use gtk4::prelude::BoxExt;
use gtk4::prelude::{AccessibleExtManual, ButtonExt, CheckButtonExt, EditableExt, WidgetExt};
use keyringd_core::application::PasskeyTransport;
use keyringd_core::application::RoamingKeyChoice;
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;
use keyringd_ui_core::profile_setup_window::WizardPage;

use keyringd_ui_core::profile_setup_window::ProfileSetupWindowState;
use keyringd_ui_core::profile_setup_window::{EditingPage, ProfileSetupEvent, ProfileSetupNotice};
use keyringd_ui_core::runtime::UiEventTarget;
use keyringd_ui_core::text as ui_text;
use libadwaita::prelude::EntryRowExt;
use std::cell::Cell;
use std::rc::Rc;

pub(in crate::app::ui) struct ProfileSetupWizardView {
    steps: [gtk4::Label; 3],
    root: libadwaita::ToolbarView,
    back: gtk4::Button,
    form: ProfileFormPage,
    completion: CompletionPage,
    stack: gtk4::Stack,
    not_found: PasskeyNotFoundPage,
    selection: PasskeySelectionPage,
    interaction: ProfileSetupInteractionPage,
    rendering: Rc<Cell<bool>>,
}

impl ProfileSetupWizardView {
    pub(in crate::app::ui) fn new(events: UiEventTarget<ProfileSetupEvent>) -> Self {
        let form = ProfileFormPage::render();
        let completion = CompletionPage::render();
        let selection = PasskeySelectionPage::new(events.clone());
        let not_found = PasskeyNotFoundPage::render(events.clone());
        let interaction = ProfileSetupInteractionPage::new(events.clone());
        let stack = Self::page_stack();
        for page in [
            &form.root,
            &completion.root,
            selection.widget(),
            &not_found.root,
            interaction.widget().upcast_ref(),
        ] {
            stack.add_child(page);
        }
        stack.set_visible_child(&form.root);
        let back = gtk4::Button::builder()
            .icon_name("go-previous-symbolic")
            .tooltip_text(ui_text::BACK)
            .build();
        back.update_property(&[gtk4::accessible::Property::Label(ui_text::BACK)]);
        let header = libadwaita::HeaderBar::new();
        header.pack_start(&back);
        header.set_title_widget(Some(&libadwaita::WindowTitle::new(
            ui_text::PROFILE_SETUP_TITLE,
            "",
        )));
        let root = libadwaita::ToolbarView::new();
        root.add_top_bar(&header);
        let layout = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        let side = gtk4::Box::new(gtk4::Orientation::Vertical, 26);
        side.add_css_class("sidebar");
        let steps = std::array::from_fn(|i| {
            let label = gtk4::Label::builder()
                .wrap(true)
                .max_width_chars(18)
                .xalign(0.0)
                .margin_start(20)
                .margin_end(20)
                .margin_top(if i == 0 { 30 } else { 0 })
                .build();
            side.append(&label);
            label
        });
        layout.append(&side);
        stack.set_hexpand(true);
        layout.append(&stack);
        root.set_content(Some(&layout));
        let rendering = Rc::new(Cell::new(false));
        let name_events = events.clone();
        form.name.connect_changed(move |name| {
            name_events.send(ProfileSetupEvent::NameChanged(name.text().to_string()))
        });
        let create = form.create.downgrade();
        form.name.connect_entry_activated(move |_| {
            if let Some(create) = create.upgrade() {
                create.emit_clicked();
            }
        });
        for (button, choice) in [
            (form.create_passkey.widget(), RoamingKeyChoice::CreateNew),
            (form.existing_passkey.widget(), RoamingKeyChoice::Existing),
        ] {
            let events = events.clone();
            let rendering = rendering.clone();
            button.connect_toggled(move |button| {
                if button.is_active() && !rendering.get() {
                    events.send(ProfileSetupEvent::RoamingKeyChanged(choice));
                }
            });
        }
        for (button, event) in [
            (
                form.phone.widget(),
                ProfileSetupEvent::TransportChanged(PasskeyTransport::Hybrid),
            ),
            (
                form.usb.widget(),
                ProfileSetupEvent::TransportChanged(PasskeyTransport::Usb),
            ),
            (form.p256.widget(), ProfileSetupEvent::CaP384Changed(false)),
            (form.p384.widget(), ProfileSetupEvent::CaP384Changed(true)),
        ] {
            let events = events.clone();
            let rendering = rendering.clone();
            button.connect_toggled(move |b| {
                if b.is_active() && !rendering.get() {
                    events.send(event.clone());
                }
            });
        }
        let toggle = events.clone();
        let updating = rendering.clone();
        form.auth.connect_active_notify(move |_| {
            if !updating.get() {
                toggle.send(ProfileSetupEvent::LocalAuthenticationToggled);
            }
        });
        for (button, format) in [
            (
                form.sk_format.widget(),
                SshSignatureAlgorithm::SkEcdsaSha2NistP256,
            ),
            (
                form.ecdsa_format.widget(),
                SshSignatureAlgorithm::EcdsaSha2NistP256,
            ),
            (
                form.ecdsa_p384_format.widget(),
                SshSignatureAlgorithm::EcdsaSha2NistP384,
            ),
        ] {
            let events = events.clone();
            let rendering = rendering.clone();
            button.connect_toggled(move |button| {
                if button.is_active() && !rendering.get() {
                    events.send(ProfileSetupEvent::SignatureAlgorithmChanged(format.clone()));
                }
            });
        }
        for expander in [&form.ca, &form.advanced] {
            let events = events.clone();
            let rendering = rendering.clone();
            expander.connect_expanded_notify(move |_| {
                if !rendering.get() {
                    events.send(ProfileSetupEvent::AdvancedSettingsToggled);
                }
            });
        }
        for (button, event) in [
            (&back, ProfileSetupEvent::BackRequested),
            (&form.create, ProfileSetupEvent::SetupRequested),
            (&form.cancel, ProfileSetupEvent::Dismissed),
            (&completion.done, ProfileSetupEvent::Dismissed),
            (
                &completion.open_trust_entries,
                ProfileSetupEvent::ShowTrustEntries,
            ),
            (
                &selection.continue_button,
                ProfileSetupEvent::CredentialSelectionConfirmed,
            ),
            (&selection.cancel, ProfileSetupEvent::Dismissed),
            (
                &not_found.continue_button,
                ProfileSetupEvent::PasskeyNotFoundChoiceConfirmed,
            ),
            (&not_found.cancel, ProfileSetupEvent::Dismissed),
        ] {
            let events = events.clone();
            button.connect_clicked(move |_| events.send(event.clone()));
        }
        Self {
            steps,
            root,
            back,
            form,
            completion,
            stack,
            not_found,
            selection,
            interaction,
            rendering,
        }
    }

    fn page_stack() -> gtk4::Stack {
        gtk4::Stack::builder()
            .transition_type(gtk4::StackTransitionType::Crossfade)
            .transition_duration(180)
            .vhomogeneous(true)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(24)
            .margin_end(24)
            .build()
    }
    pub(in crate::app::ui) fn widget(&self) -> &libadwaita::ToolbarView {
        &self.root
    }
    pub(in crate::app::ui) fn render(&self, state: &ProfileSetupWindowState) {
        let running = state.is_running();
        self.back.set_visible(state.can_go_back());
        for (label, text) in self.steps.iter().zip(state.steps()) {
            label.set_label(&text);
            if text.starts_with('●') {
                label.add_css_class("heading");
            } else {
                label.remove_css_class("heading");
            }
        }
        self.form
            .root
            .set_sensitive(!running || state.configuring_device());
        self.form.cancel.set_visible(false);
        self.form
            .name_group
            .set_visible(state.page() == WizardPage::Name);
        self.form
            .passkey_group
            .set_visible(state.page() == WizardPage::Intent);
        self.form
            .location
            .set_visible(state.page() == WizardPage::Source);
        self.form.ca.set_visible(state.show_ca());
        self.form.auth_group.set_visible(state.configuring_device());
        self.form.advanced.set_visible(state.configuring_device());
        self.form.create.set_label(state.submit_label());
        self.form.create.set_sensitive(state.can_start());
        self.rendering.set(true);
        self.form.auth.set_active(state.local_auth());
        self.form
            .sk_format
            .widget()
            .set_active(state.signature_algorithm() == SshSignatureAlgorithm::SkEcdsaSha2NistP256);
        self.form
            .ecdsa_format
            .widget()
            .set_active(state.signature_algorithm() == SshSignatureAlgorithm::EcdsaSha2NistP256);
        self.form
            .ecdsa_p384_format
            .widget()
            .set_active(state.signature_algorithm() == SshSignatureAlgorithm::EcdsaSha2NistP384);
        self.form
            .phone
            .widget()
            .set_active(state.transport() == PasskeyTransport::Hybrid);
        self.form
            .usb
            .widget()
            .set_active(state.transport() == PasskeyTransport::Usb);
        self.form.p256.widget().set_active(!state.ca_p384());
        self.form.p384.widget().set_active(state.ca_p384());
        self.form.ca.set_expanded(state.ca_expanded());
        self.form.advanced.set_expanded(state.advanced_settings());
        self.form.ca.set_label(Some(state.advanced_label()));
        self.form.advanced.set_label(Some(state.advanced_label()));
        self.form.create_passkey.widget().set_active(
            state.intent_selected() && state.roaming_key() == RoamingKeyChoice::CreateNew,
        );
        self.form.existing_passkey.widget().set_active(
            state.intent_selected() && state.roaming_key() == RoamingKeyChoice::Existing,
        );
        self.rendering.set(false);
        let presentation = state.interaction_presentation();
        self.interaction.render(&presentation);
        if matches!(
            state.screen(),
            keyringd_ui_core::profile_setup_window::ProfileSetupScreen::Credentials
        ) && let Some(selection) = state.credential_selection()
        {
            self.selection.render(selection);
            self.selection
                .header
                .heading
                .set_label(ui_text::PROFILE_SETUP_CHOOSE_PASSKEY);
            self.selection
                .header
                .body
                .set_label(ui_text::PROFILE_SETUP_CHOOSE_PASSKEY_DESCRIPTION);
            self.show_page(self.selection.widget());
        } else if !presentation.is_hidden() {
            self.show_page(self.interaction.widget().upcast_ref());
        } else if let Some(EditingPage::PasskeyNotFound(choice)) = state.editing_page() {
            self.not_found.render_choice(choice);
            self.not_found
                .header
                .heading
                .set_label(ui_text::PROFILE_SETUP_NOT_FOUND_TITLE);
            self.not_found
                .header
                .body
                .set_label(ui_text::PROFILE_SETUP_NOT_FOUND);
            self.show_page(&self.not_found.root);
        } else if !matches!(state, ProfileSetupWindowState::Completed { .. }) {
            self.form.header.heading.set_label(state.heading());
            self.form.header.body.set_label(state.guidance());
            self.show_page(&self.form.root);
        }
        let status = state
            .progress()
            .filter(|_| !state.configuring_device())
            .map(keyringd_ui_core::profile_setup_window::progress_message)
            .or_else(|| state.notice().map(ProfileSetupNotice::message));
        if let Some(status) = status {
            self.form.status.set_label(status);
            self.form.status.set_visible(true);
        } else {
            self.form.status.set_visible(false);
        }
        if matches!(
            state.notice(),
            Some(
                ProfileSetupNotice::MissingName
                    | ProfileSetupNotice::OperationFailed(_)
                    | ProfileSetupNotice::PasskeyNotFound
                    | ProfileSetupNotice::NewPasskeyAfterFailedRecovery
            )
        ) {
            self.form.status.add_css_class("error");
        } else {
            self.form.status.remove_css_class("error");
        }
        if let Some(profile) = state.completed_profile() {
            self.completion
                .header
                .heading
                .set_label(ui_text::PROFILE_SETUP_COMPLETED_TITLE);
            self.completion.header.body.set_label(
                &keyringd_ui_core::profile_setup_window::completed_description(
                    profile.display_name(),
                ),
            );
            self.show_page(&self.completion.root);
            self.completion.done.grab_focus();
        }
    }
    fn show_page(&self, page: &gtk4::Widget) {
        if self.stack.visible_child().as_ref() != Some(page) {
            self.stack.set_visible_child(page);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk4::prelude::{EditableExt, GtkWindowExt};
    use keyringd_core::application::KeyringdApplication;
    use keyringd_core::application::ProfileSetupRequest;
    use keyringd_core::test_support::{
        MemoryProfileRepository, SoftwareDeviceKey, TestPasskeyService,
    };
    use keyringd_ui_core::key_operation::AuthenticatorPromptPurpose;
    use keyringd_ui_core::profile_setup_window::HybridPrompt;
    use keyringd_ui_core::profile_setup_window::ProfileSetupInteractionPresentation;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    keyringd_testkit::scenario! {
        group "ProfileSetupWizardView::render" {
            case "Show the correct controls before and after creating the Roaming Key" {
                verify "switch pages without sending input events during rendering" {
                    gtk4::test_synced(|| {
                        use keyringd_ui_core::ComponentModel;
                        use keyringd_ui_core::profile_setup_window::ProfileSetupWindowEvent;
                        libadwaita::init().unwrap();
                        let view=ProfileSetupWizardView::new(UiEventTarget::new(|_|panic!("unexpected input")));
                        let mut state=ProfileSetupWindowState::default();
                        view.render(&state);
                        assert!(view.form.name_group.is_visible());
                        assert!(!view.form.advanced.is_visible());
                        state.update(ProfileSetupEvent::NameChanged("Work".into()).into());
                        state.update(ProfileSetupEvent::SetupRequested.into());
                        view.render(&state);
                        assert!(view.form.passkey_group.is_visible());
                        assert!(!view.form.create.is_sensitive());
                        state.update(ProfileSetupEvent::RoamingKeyChanged(RoamingKeyChoice::CreateNew).into());
                        state.update(ProfileSetupEvent::SetupRequested.into());
                        state.update(ProfileSetupEvent::TransportChanged(PasskeyTransport::Usb).into());
                        state.update(ProfileSetupEvent::AdvancedSettingsToggled.into());
                        view.render(&state);
                        assert!(view.form.ca.is_visible() && view.form.ca.is_expanded());
                        state.update(ProfileSetupEvent::SetupRequested.into());
                        state.update(ProfileSetupWindowEvent::DeviceConfigurationRequested);
                        view.render(&state);
                        assert!(!view.back.is_visible());
                        assert!(view.form.auth_group.is_visible() && view.form.advanced.is_visible());
                        assert!(!view.form.advanced.is_expanded());
                        assert_eq!(view.form.create.label().as_deref(),Some("Create Device Key"));
                    });
                }
            }
        }
    }

    fn settle_layout() {
        let context = gtk4::glib::MainContext::default();
        let deadline = Instant::now() + Duration::from_millis(300);
        while Instant::now() < deadline {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWizardView::render" {
            case "Completion does not expand to fit the hidden profile form" {
                verify "size the completion page independently of the hidden form" {
                    let profile = tokio::runtime::Runtime::new().unwrap().block_on(async {
                        let app = KeyringdApplication::new(
                            SoftwareDeviceKey::generating(),
                            TestPasskeyService::new(),
                            Arc::new(MemoryProfileRepository::default()),
                        )
                        .unwrap();
                        app.setup_profile(
                            &Default::default(),
                        &Default::default(),
                            ProfileSetupRequest::new("recovered-phone-pc".into(), RoamingKeyChoice::CreateNew),
                            keyringd_core::test_support::default_setup_interaction(),
                        )
                        .await
                        .unwrap();
                        app.profiles().pop().unwrap()
                    });
                    gtk4::test_synced(move || {
                        libadwaita::init().unwrap();
                        let view = ProfileSetupWizardView::new(UiEventTarget::new(|_| {}));
                        view.form.name.set_text("recovered-phone-pc");
                        view.render(&ProfileSetupWindowState::editing());
                        view.interaction.render(
                            &ProfileSetupInteractionPresentation::HybridQr(HybridPrompt {
                                operation_id: keyringd_fido_client::OperationId::new(1),
                                value: "FIDO:/123456789".into(),
                                context: AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey,
                                unavailable: None,
                                security_key_available: false,
                            }),
                        );
                        view.show_page(view.interaction.widget().upcast_ref());
                        const DEFAULT_WIDTH: i32 = 820;
                        let window = libadwaita::Window::builder()
                            .default_width(DEFAULT_WIDTH)
                            .default_height(636)
                            .content(view.widget())
                            .build();
                        window.present();
                        settle_layout();
                        let qr_width = window.width();
                        view.render(&ProfileSetupWindowState::Completed { profile: Box::new(profile), window_error: None });
                        settle_layout();
                        let completed_width = window.width();
                        window.close();
                        // GTK may reserve part of the requested width for window decorations.
                        assert!((1..=DEFAULT_WIDTH).contains(&qr_width), "QR width: {qr_width}");
                        assert_eq!(completed_width, qr_width);
                    });
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWizardView::render" {
            case "Wizard emits typed inputs without owning application state" {
                verify "emit typed wizard events for form, navigation, and completion input" {
                    gtk4::test_synced(|| {
                        libadwaita::init().unwrap();
                        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
                        let output = events.clone();
                        let view = ProfileSetupWizardView::new(UiEventTarget::new(move |event| {
                            output.borrow_mut().push(event)
                        }));
                        view.render(&ProfileSetupWindowState::editing());
                        assert!(events.borrow().is_empty());
                        view.form.name.set_text("test");
                        view.form.create.emit_clicked();
                        view.back.emit_clicked();
                        assert!(
                            matches!(&events.borrow()[0], ProfileSetupEvent::NameChanged(name) if name == "test")
                        );
                        assert!(matches!(
                            &events.borrow()[1],
                            ProfileSetupEvent::SetupRequested
                        ));
                        assert!(matches!(
                            &events.borrow()[2],
                            ProfileSetupEvent::BackRequested
                        ));
                    });
                }
            }
        }
    }
}
