use super::signature_window::SignatureWindow;
use crate::app::ui::Layout;
use crate::app::ui::profile_setup_wizard::ProfileSetupActionTarget;
use crate::app::ui::profile_setup_wizard::ProfileSetupControls;
use keyringd_core::application::RoamingKeyLocation;
use keyringd_ui_core::profile_setup_window::UsbKeyMethod;
use keyringd_ui_core::profile_setup_window::WizardPage;
use std::cell::RefCell;

use keyringd_ui_core::text as ui_text;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSColor, NSControlStateValueOff, NSControlStateValueOn, NSFont,
    NSStackView, NSSwitch, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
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
    intent: Retained<NSView>,
    location: Retained<NSView>,
    preparation: Retained<NSStackView>,
    method: Retained<NSView>,
    fido: Retained<NSButton>,
    piv: Retained<NSButton>,
    phone: Retained<NSButton>,
    usb: Retained<NSButton>,
    auth: Retained<NSSwitch>,
    auth_group: Retained<NSView>,

    name: Retained<NSTextField>,
    create_new: Retained<NSButton>,
    recover: Retained<NSButton>,

    pub(super) advanced: Retained<NSButton>,
    question: Retained<NSTextField>,
    settings: RefCell<Option<SignatureWindow>>,
    events: UiEventTarget<ProfileSetupEvent>,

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
        let (create_new, create_target) = ProfileSetupControls::radio(
            ui_text::SETUP_CREATE.0,
            "profile-setup.create-new-passkey",
            ProfileSetupEvent::RoamingKeyChanged(RoamingKeyChoice::CreateNew),
            events.clone(),
            mtm,
        );
        let (recover, recover_target) = ProfileSetupControls::radio(
            ui_text::SETUP_RECOVER.0,
            "profile-setup.use-existing-passkey",
            ProfileSetupEvent::RoamingKeyChanged(RoamingKeyChoice::Existing),
            events.clone(),
            mtm,
        );
        let advanced_target = ProfileSetupActionTarget::new(
            mtm,
            events.clone(),
            ProfileSetupEvent::SignatureSettingsRequested,
        );
        let advanced = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(ui_text::PROFILE_SETUP_ADVANCED),
                Some(&advanced_target),
                Some(sel!(performAction:)),
                mtm,
            )
        };
        advanced.setAccessibilityIdentifier(Some(&NSString::from_str(
            "profile-setup.advanced-settings",
        )));
        let (phone, phone_target) = ProfileSetupControls::radio(
            ui_text::SETUP_PHONE.0,
            "profile-setup.phone",
            ProfileSetupEvent::LocationChanged(RoamingKeyLocation::PhoneOrTablet),
            events.clone(),
            mtm,
        );
        let (usb, usb_target) = ProfileSetupControls::radio(
            ui_text::SETUP_USB.0,
            "profile-setup.usb",
            ProfileSetupEvent::LocationChanged(RoamingKeyLocation::SecurityKey),
            events.clone(),
            mtm,
        );
        let auth_target = ProfileSetupActionTarget::new(
            mtm,
            events.clone(),
            ProfileSetupEvent::LocalAuthenticationToggled,
        );
        let auth = NSSwitch::new(mtm);
        unsafe {
            auth.setTarget(Some(&auth_target));
            auth.setAction(Some(sel!(performAction:)));
        }
        auth.setAccessibilityIdentifier(Some(&NSString::from_str("profile-setup.local-auth")));
        let title = NSString::from_str(ui_text::SETUP_LOCAL_AUTH);
        auth.setAccessibilityLabel(Some(&title));
        auth.setAccessibilityHelp(Some(&NSString::from_str(ui_text::SETUP_AUTH_MACOS)));
        let auth_label = NSTextField::labelWithString(&title, mtm);
        let auth_help = ProfileSetupControls::label(ui_text::SETUP_AUTH_MACOS, 12.0, false, mtm);
        let labels = Layout::stack(
            &[&auth_label, &auth_help],
            NSUserInterfaceLayoutOrientation::Vertical,
            2.0,
            mtm,
        );
        Layout::flexible_width(&labels);
        let row = Layout::stack(
            &[&labels, &auth],
            NSUserInterfaceLayoutOrientation::Horizontal,
            16.0,
            mtm,
        );
        let auth_group = Layout::group(&[&row], false, mtm);
        let intent = ProfileSetupControls::choice_group(
            &[
                (&create_new, ui_text::SETUP_CREATE.1),
                (&recover, ui_text::SETUP_RECOVER.1),
            ],
            56.0,
            mtm,
        );
        let location = ProfileSetupControls::choice_group(
            &[
                (&phone, ui_text::SETUP_PHONE.1),
                (&usb, ui_text::SETUP_USB.1),
            ],
            56.0,
            mtm,
        );
        let (fido, fido_target) = ProfileSetupControls::radio(
            ui_text::SETUP_USB_PASSKEY.0,
            "profile-setup.usb-passkey",
            ProfileSetupEvent::UsbMethodSelected(UsbKeyMethod::Passkey),
            events.clone(),
            mtm,
        );
        let (piv, piv_target) = ProfileSetupControls::radio(
            ui_text::SETUP_USB_PIV.0,
            "profile-setup.usb-piv",
            ProfileSetupEvent::UsbMethodSelected(UsbKeyMethod::Piv),
            events.clone(),
            mtm,
        );
        let method = ProfileSetupControls::choice_group(
            &[
                (&fido, ui_text::SETUP_USB_PASSKEY.1),
                (&piv, ui_text::SETUP_USB_PIV.1),
            ],
            64.0,
            mtm,
        );
        for group in [&intent, &location, &method] {
            Layout::height(group, group.frame().size.height);
        }
        let targets = vec![
            fido_target,
            piv_target,
            advanced_target,
            phone_target,
            usb_target,
            auth_target,
            create_target,
            recover_target,
        ];
        let status = ProfileSetupControls::label("", 13.0, false, mtm);
        status.setAccessibilityIdentifier(Some(&NSString::from_str("profile-setup.status")));
        let rows = ui_text::SETUP_PHONE_INSTRUCTIONS
            .into_iter()
            .zip([
                "antenna.radiowaves.left.and.right",
                "qrcode.viewfinder",
                "iphone",
            ])
            .map(|((title, description), symbol)| {
                use objc2_app_kit::{NSImage, NSImageView};
                let heading = ProfileSetupControls::label(title, 13.0, true, mtm);
                let help = ProfileSetupControls::label(description, 13.0, false, mtm);
                Layout::flexible_width(&help);
                let labels = Layout::stack(
                    &[&heading, &help],
                    NSUserInterfaceLayoutOrientation::Vertical,
                    4.0,
                    mtm,
                );
                Layout::flexible_width(&labels);
                let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str(symbol),
                    None,
                )
                .map(|image| NSImageView::imageViewWithImage(&image, mtm));
                let mut views: Vec<&NSView> = Vec::new();
                if let Some(icon) = &image {
                    icon.setContentTintColor(Some(&NSColor::controlAccentColor()));
                    Layout::width(icon, 24.0);
                    views.push(icon);
                }
                views.push(&labels);
                Layout::stack(
                    &views,
                    NSUserInterfaceLayoutOrientation::Horizontal,
                    12.0,
                    mtm,
                )
            })
            .collect::<Vec<_>>();
        let row_views = rows.iter().map(|row| &**row as &NSView).collect::<Vec<_>>();
        let preparation = Layout::stack(
            &row_views,
            NSUserInterfaceLayoutOrientation::Vertical,
            22.0,
            mtm,
        );
        for row in row_views {
            Layout::fill_width(row, &preparation);
        }
        let question = ProfileSetupControls::label("", 13.0, true, mtm);
        let form_container = ProfileSetupControls::stack(
            &[
                &name_label,
                &name,
                &question,
                &intent,
                &location,
                &method,
                &preparation,
                &auth_group,
                &status,
            ],
            NSUserInterfaceLayoutOrientation::Vertical,
            mtm,
        );
        form_container.setSpacing(12.0);
        parent.addSubview(&form_container);
        Layout::pin_top(&form_container, parent);
        for view in [
            &*name as &NSView,
            &*status,
            &*question,
            &*intent,
            &*location,
            &*method,
            &*preparation,
            &*auth_group,
        ] {
            Layout::fill_width(view, &form_container);
        }
        let name_delegate = ProfileNameFieldDelegate::new(mtm, name.clone(), events.clone());
        unsafe {
            name.setDelegate(Some(ProtocolObject::from_ref(&*name_delegate)));
        }
        Self {
            name_label,
            intent,
            location,
            preparation,
            method,
            fido,
            piv,
            phone,
            usb,
            auth,
            auth_group,

            root: form_container,
            status,
            _targets: targets,
            name,
            create_new,
            recover,

            advanced,
            question,
            settings: RefCell::default(),
            events,

            _name_delegate: name_delegate,
        }
    }

    pub(crate) fn view(&self) -> &NSView {
        &self.root
    }

    pub(crate) fn focus_name(&self) {
        if let Some(window) = self.name.window() {
            window.makeFirstResponder(Some(&self.name));
        }
    }

    pub(crate) fn render(&self, state: &ProfileSetupWindowState) {
        self.status
            .setStringValue(&NSString::from_str(state.notice_message().unwrap_or("")));
        let status_color = if state.notice().is_some_and(|notice| notice.is_error()) {
            NSColor::systemRedColor()
        } else if state.notice().is_some_and(|notice| notice.is_warning()) {
            NSColor::systemOrangeColor()
        } else {
            NSColor::secondaryLabelColor()
        };
        self.status.setTextColor(Some(&status_color));

        self.status.setHidden(state.notice_message().is_none());
        let editable = state.is_editing() || state.configuring_device();
        let page = state.page();
        // AppKit owns the ongoing composition until the field editor finishes.
        if self.name.currentEditor().is_none()
            && self.name.stringValue().to_string() != state.name()
        {
            self.name.setStringValue(&NSString::from_str(state.name()));
        }
        self.name_label.setHidden(page != WizardPage::Name);
        self.name.setHidden(page != WizardPage::Name);
        self.question.setHidden(state.question().is_none());
        self.question
            .setStringValue(&NSString::from_str(state.question().unwrap_or_default()));
        self.intent.setHidden(page != WizardPage::Intent);
        self.location.setHidden(page != WizardPage::Source);
        self.preparation
            .setHidden(page != WizardPage::PhonePreparation);
        self.method.setHidden(page != WizardPage::UsbMethod);
        self.auth_group.setHidden(!state.configuring_device());
        self.auth.setEnabled(editable);
        self.auth.setState(if state.local_auth() {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        self.advanced.setHidden(!state.can_edit_signature());
        if let Some(draft) = state.signature_draft() {
            if let Some(parent) = self.advanced.window() {
                self.settings
                    .borrow_mut()
                    .get_or_insert_with(|| {
                        SignatureWindow::new(&parent, draft, self.events.clone())
                    })
                    .render(draft);
            }
        } else if let Some(settings) = self.settings.take() {
            settings.close();
        }
        for (button, selected) in [
            (&self.piv, state.using_piv()),
            (&self.fido, !state.using_piv()),
            (
                &self.phone,
                state.location() == RoamingKeyLocation::PhoneOrTablet,
            ),
            (
                &self.usb,
                state.location() == RoamingKeyLocation::SecurityKey,
            ),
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
