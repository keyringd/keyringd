use crate::app::ui::Layout;
use crate::app::ui::profile_setup_wizard::ProfileSetupActionTarget;
use crate::app::ui::profile_setup_wizard::ProfileSetupControls;
use keyringd_core::application::PasskeyTransport;
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;
use keyringd_ui_core::profile_setup_window::WizardPage;

use keyringd_ui_core::text as ui_text;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSColor, NSControlStateValueOff, NSControlStateValueOn, NSFont,
    NSStackView, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::NSString;

use keyringd_ui_core::runtime::UiEventTarget;

use crate::app::ui::profile_setup_wizard::ProfileSetupEvent;
use keyringd_core::application::RoamingKeyChoice;
use keyringd_ui_core::profile_setup_window::ProfileSetupWindowState;

use super::ProfileNameFieldDelegate;

pub(crate) struct ProfileFormView {
    root: Retained<NSStackView>,
    status: Retained<NSTextField>,
    _targets: Vec<Retained<ProfileSetupActionTarget>>,
    name_label: Retained<NSTextField>,
    create_help: Retained<NSTextField>,
    recover_help: Retained<NSTextField>,
    phone: Retained<NSButton>,
    usb: Retained<NSButton>,
    auth: Retained<NSButton>,
    auth_help: Retained<NSTextField>,
    ca_group: Retained<NSStackView>,
    p256: Retained<NSButton>,
    p384: Retained<NSButton>,
    name: Retained<NSTextField>,
    create_new: Retained<NSButton>,
    recover: Retained<NSButton>,
    sk_format: Retained<NSButton>,
    ecdsa_format: Retained<NSButton>,
    ecdsa_p384_format: Retained<NSButton>,
    advanced: Retained<NSButton>,
    format_group: Retained<NSStackView>,
    _name_delegate: Retained<ProfileNameFieldDelegate>,
}

impl ProfileFormView {
    pub(crate) fn new(
        parent: &NSView,
        events: UiEventTarget<ProfileSetupEvent>,
        mtm: MainThreadMarker,
    ) -> Self {
        let name_label = ProfileSetupControls::label(ui_text::PROFILE_SETUP_NAME, 13.0, true, mtm);
        let name = NSTextField::new(mtm);
        name.setFont(Some(&NSFont::systemFontOfSize(13.0)));
        name.setAccessibilityIdentifier(Some(&NSString::from_str("profile-setup.name")));
        name.setPlaceholderString(Some(&NSString::from_str(
            ui_text::PROFILE_SETUP_NAME_PLACEHOLDER,
        )));
        Layout::height(&name, 28.0);
        let create_help = ProfileSetupControls::label(
            ui_text::PROFILE_SETUP_CREATE_PASSKEY_DESCRIPTION,
            12.0,
            false,
            mtm,
        );
        let recover_help = ProfileSetupControls::label(
            ui_text::PROFILE_SETUP_EXISTING_PASSKEY_DESCRIPTION,
            12.0,
            false,
            mtm,
        );
        let (create_new, create_target) = ProfileSetupControls::radio(
            ui_text::PROFILE_SETUP_CREATE_PASSKEY,
            "profile-setup.create-new-passkey",
            ProfileSetupEvent::RoamingKeyChanged(RoamingKeyChoice::CreateNew),
            events.clone(),
            mtm,
        );
        let (recover, recover_target) = ProfileSetupControls::radio(
            ui_text::PROFILE_SETUP_EXISTING_PASSKEY,
            "profile-setup.use-existing-passkey",
            ProfileSetupEvent::RoamingKeyChanged(RoamingKeyChoice::Existing),
            events.clone(),
            mtm,
        );
        let advanced_target = ProfileSetupActionTarget::new(
            mtm,
            events.clone(),
            ProfileSetupEvent::AdvancedSettingsToggled,
        );
        let advanced = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(ui_text::PROFILE_SETUP_ADVANCED_COLLAPSED),
                Some(&advanced_target),
                Some(sel!(performAction:)),
                mtm,
            )
        };
        advanced.setAccessibilityIdentifier(Some(&NSString::from_str(
            "profile-setup.advanced-settings",
        )));
        let format_label =
            ProfileSetupControls::label(ui_text::PROFILE_SETUP_SIGNATURE_FORMAT, 13.0, true, mtm);
        let format_description = ProfileSetupControls::label(
            ui_text::PROFILE_SETUP_SIGNATURE_DESCRIPTION,
            12.0,
            false,
            mtm,
        );
        let (sk_format, sk_target) = ProfileSetupControls::radio(
            ui_text::PROFILE_SETUP_SECURITY_KEY_FORMAT,
            "profile-setup.sk-format",
            ProfileSetupEvent::SignatureAlgorithmChanged(
                SshSignatureAlgorithm::SkEcdsaSha2NistP256,
            ),
            events.clone(),
            mtm,
        );
        let sk_description = ProfileSetupControls::label(
            ui_text::PROFILE_SETUP_SECURITY_KEY_DESCRIPTION,
            12.0,
            false,
            mtm,
        );
        let (ecdsa_format, ecdsa_target) = ProfileSetupControls::radio(
            ui_text::PROFILE_SETUP_ECDSA_FORMAT,
            "profile-setup.ecdsa-format",
            ProfileSetupEvent::SignatureAlgorithmChanged(SshSignatureAlgorithm::EcdsaSha2NistP256),
            events.clone(),
            mtm,
        );
        let ecdsa_description =
            ProfileSetupControls::label(ui_text::PROFILE_SETUP_ECDSA_DESCRIPTION, 12.0, false, mtm);
        let (ecdsa_p384_format, ecdsa_p384_target) = ProfileSetupControls::radio(
            ui_text::PROFILE_SETUP_ECDSA_P384_FORMAT,
            "profile-setup.ecdsa-p384-format",
            ProfileSetupEvent::SignatureAlgorithmChanged(SshSignatureAlgorithm::EcdsaSha2NistP384),
            events.clone(),
            mtm,
        );
        let ecdsa_p384_description = ProfileSetupControls::label(
            ui_text::PROFILE_SETUP_ECDSA_P384_DESCRIPTION,
            12.0,
            false,
            mtm,
        );
        let format_group = ProfileSetupControls::stack(
            &[
                &format_label,
                &format_description,
                &ecdsa_format,
                &ecdsa_description,
                &ecdsa_p384_format,
                &ecdsa_p384_description,
                &sk_format,
                &sk_description,
            ],
            NSUserInterfaceLayoutOrientation::Vertical,
            mtm,
        );
        format_group.setSpacing(8.0);
        format_group.setHidden(true);
        let (phone, phone_target) = ProfileSetupControls::radio(
            ui_text::SETUP_PHONE,
            "profile-setup.phone",
            ProfileSetupEvent::TransportChanged(PasskeyTransport::Hybrid),
            events.clone(),
            mtm,
        );
        let (usb, usb_target) = ProfileSetupControls::radio(
            ui_text::SETUP_USB,
            "profile-setup.usb",
            ProfileSetupEvent::TransportChanged(PasskeyTransport::Usb),
            events.clone(),
            mtm,
        );
        let (p256, default_target) = ProfileSetupControls::radio(
            ui_text::SETUP_CA_DEFAULT,
            "profile-setup.ca-p256",
            ProfileSetupEvent::CaP384Changed(false),
            events.clone(),
            mtm,
        );
        let (p384, p384_target) = ProfileSetupControls::radio(
            ui_text::SETUP_CA_P384,
            "profile-setup.ca-p384",
            ProfileSetupEvent::CaP384Changed(true),
            events.clone(),
            mtm,
        );
        let ca_title = ProfileSetupControls::label(ui_text::SETUP_CA, 13.0, true, mtm);
        let default_help =
            ProfileSetupControls::label(ui_text::SETUP_CA_DEFAULT_HELP, 12.0, false, mtm);
        let p384_help = ProfileSetupControls::label(ui_text::SETUP_CA_P384_HELP, 12.0, false, mtm);
        let ca_group = ProfileSetupControls::stack(
            &[&ca_title, &p256, &default_help, &p384, &p384_help],
            NSUserInterfaceLayoutOrientation::Vertical,
            mtm,
        );
        ca_group.setSpacing(7.0);
        let auth_target = ProfileSetupActionTarget::new(
            mtm,
            events.clone(),
            ProfileSetupEvent::LocalAuthenticationToggled,
        );
        let auth = unsafe {
            NSButton::checkboxWithTitle_target_action(
                &NSString::from_str(ui_text::SETUP_LOCAL_AUTH),
                Some(&auth_target),
                Some(sel!(performAction:)),
                mtm,
            )
        };
        auth.setAccessibilityIdentifier(Some(&NSString::from_str("profile-setup.local-auth")));
        let auth_help = ProfileSetupControls::label(
            "Use macOS authentication whenever your Secure Enclave key signs.",
            12.0,
            false,
            mtm,
        );
        let targets = vec![
            phone_target,
            usb_target,
            default_target,
            p384_target,
            auth_target,
            create_target,
            recover_target,
            advanced_target,
            sk_target,
            ecdsa_target,
            ecdsa_p384_target,
        ];
        let status = ProfileSetupControls::label("", 13.0, false, mtm);
        status.setAccessibilityIdentifier(Some(&NSString::from_str("profile-setup.status")));
        let form_container = ProfileSetupControls::stack(
            &[
                &name_label,
                &name,
                &create_new,
                &create_help,
                &recover,
                &recover_help,
                &phone,
                &usb,
                &auth,
                &auth_help,
                &advanced,
                &ca_group,
                &format_group,
                &status,
            ],
            NSUserInterfaceLayoutOrientation::Vertical,
            mtm,
        );
        form_container.setSpacing(12.0);
        parent.addSubview(&form_container);
        Layout::pin_top(&form_container, parent);
        for view in [&*name as &NSView, &*status] {
            Layout::fill_width(view, &form_container);
        }
        let name_delegate = ProfileNameFieldDelegate::new(mtm, name.clone(), events);
        unsafe {
            name.setDelegate(Some(ProtocolObject::from_ref(&*name_delegate)));
        }
        Self {
            name_label,
            create_help,
            recover_help,
            phone,
            usb,
            auth,
            auth_help,
            ca_group,
            p256,
            p384,
            root: form_container,
            status,
            _targets: targets,
            name,
            create_new,
            recover,
            sk_format,
            ecdsa_format,
            ecdsa_p384_format,
            advanced,
            format_group,
            _name_delegate: name_delegate,
        }
    }

    pub(crate) fn view(&self) -> &NSView {
        &self.root
    }

    pub(crate) fn reset(&self) {
        self.name.setStringValue(&objc2_foundation::NSString::new());
        if let Some(window) = self.name.window() {
            window.makeFirstResponder(Some(&self.name));
        }
    }

    pub(crate) fn render(&self, state: &ProfileSetupWindowState) {
        self.status
            .setStringValue(&NSString::from_str(state.notice_message().unwrap_or("")));
        let status_color = if state.notice().is_some_and(|notice| notice.is_error()) {
            NSColor::systemRedColor()
        } else {
            NSColor::secondaryLabelColor()
        };
        self.status.setTextColor(Some(&status_color));

        self.status.setHidden(state.notice_message().is_none());
        let editable = state.is_editing() || state.configuring_device();
        let page = state.page();
        self.name_label.setHidden(page != WizardPage::Name);
        self.name.setHidden(page != WizardPage::Name);
        self.create_help.setHidden(page != WizardPage::Intent);
        self.recover_help.setHidden(page != WizardPage::Intent);
        self.create_new.setHidden(page != WizardPage::Intent);
        self.recover.setHidden(page != WizardPage::Intent);
        self.phone.setHidden(page != WizardPage::Source);
        self.usb.setHidden(page != WizardPage::Source);
        self.auth.setHidden(!state.configuring_device());
        self.auth_help.setHidden(!state.configuring_device());
        self.advanced
            .setHidden(!state.show_ca() && !state.configuring_device());
        self.ca_group
            .setHidden(!state.show_ca() || !state.ca_expanded());
        for (button, selected) in [
            (&self.phone, state.transport() == PasskeyTransport::Hybrid),
            (&self.usb, state.transport() == PasskeyTransport::Usb),
            (&self.p256, !state.ca_p384()),
            (&self.p384, state.ca_p384()),
            (&self.auth, state.local_auth()),
        ] {
            button.setState(if selected {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
        }
        self.name.setEnabled(editable);
        self.create_new.setEnabled(editable);
        self.recover.setEnabled(editable);
        self.advanced.setEnabled(editable);
        self.sk_format.setEnabled(editable);
        self.ecdsa_format.setEnabled(editable);
        self.ecdsa_p384_format.setEnabled(editable);
        let open = if state.show_ca() {
            state.ca_expanded()
        } else {
            state.advanced_settings()
        };
        self.advanced.setTitle(&NSString::from_str(&format!(
            "{} {}",
            if open { "▾" } else { "▸" },
            state.advanced_label()
        )));
        self.format_group
            .setHidden(!state.configuring_device() || !state.advanced_settings());
        self.sk_format.setState(
            if state.signature_algorithm() == SshSignatureAlgorithm::SkEcdsaSha2NistP256 {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            },
        );
        self.ecdsa_format.setState(
            if state.signature_algorithm() == SshSignatureAlgorithm::EcdsaSha2NistP256 {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            },
        );
        self.ecdsa_p384_format.setState(
            if state.signature_algorithm() == SshSignatureAlgorithm::EcdsaSha2NistP384 {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            },
        );
        self.create_new.setState(
            if state.intent_selected() && state.roaming_key() == RoamingKeyChoice::CreateNew {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            },
        );
        self.recover.setState(
            if state.intent_selected() && state.roaming_key() == RoamingKeyChoice::Existing {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            },
        );
    }
}
