use keyringd_core::application::{PasskeyTransport, RoamingKeyChoice};
use keyringd_ui_core::profile_setup_window::WizardPage;
use keyringd_ui_core::text as ui_text;
use windows_reactor::{KeyExt, ToggleSwitch};

use keyringd_ui_core::runtime::UiEventTarget;

use windows_reactor::{Element, HorizontalAlignment, LayoutExt, ThemeRef, border, text_block};

use keyringd_ui_core::profile_setup_window::ProfileSetupEvent as FormEvent;
use keyringd_ui_core::profile_setup_window::ProfileSetupWindowState;

use windows_reactor::{
    AccessibilityExt, ElementRef, ElementRefExt, InfoBar, InfoBarSeverity, TextBoxHandle,
    TextStyleExt, button, text_box, vstack,
};

pub(crate) struct ProfileFormPage;

impl ProfileFormPage {
    pub(crate) fn render(
        state: &ProfileSetupWindowState,
        name_input: ElementRef<TextBoxHandle>,
        on_event: UiEventTarget<FormEvent>,
    ) -> Element {
        let name_event = on_event.clone();
        let target = on_event.clone();
        let settings: Element = if state.can_edit_signature() {
            button(ui_text::PROFILE_SETUP_ADVANCED)
                .automation_id("profile-setup-advanced-settings")
                .horizontal_alignment(HorizontalAlignment::Left)
                .on_click(move || target.send(FormEvent::SignatureSettingsRequested))
                .into()
        } else {
            Element::Empty
        };
        let choice_event = on_event.clone();
        let cancelled: Element = if state.cancelled() {
            text_block(ui_text::PROFILE_SETUP_CANCELLED)
                .automation_id("profile-setup-cancelled")
                .wrap()
                .into()
        } else {
            border(text_block("")).height(0.0).into()
        };
        let error: Element = state
            .error()
            .map(|message| {
                InfoBar::new(message)
                    .automation_id("profile-setup-error")
                    .automation_name(message)
                    .severity(InfoBarSeverity::Error)
                    .is_open(true)
                    .into()
            })
            .unwrap_or_else(|| border(text_block("")).height(0.0).into());
        let page: Element = match state.page() {
            WizardPage::Name => text_box(state.name())
                .automation_id("profile-setup-name")
                .element_ref(&name_input)
                .header(ui_text::PROFILE_SETUP_NAME)
                .on_text_changed(move |name| name_event.send(FormEvent::NameChanged(name)))
                .into(),
            WizardPage::Intent => super::choice_group::choice_group(
                "profile-setup-passkey-choice",
                [ui_text::SETUP_CREATE, ui_text::SETUP_RECOVER],
                state
                    .intent_selected()
                    .then(|| usize::from(state.roaming_key() == RoamingKeyChoice::Existing)),
                move |index| {
                    choice_event.send(FormEvent::RoamingKeyChanged(if index == 0 {
                        RoamingKeyChoice::CreateNew
                    } else {
                        RoamingKeyChoice::Existing
                    }))
                },
            ),
            WizardPage::Source => vstack((
                super::choice_group::choice_group(
                    "profile-setup-location",
                    [ui_text::SETUP_PHONE, ui_text::SETUP_USB],
                    match state.transport() {
                        PasskeyTransport::Automatic => None,
                        PasskeyTransport::Hybrid => Some(0),
                        PasskeyTransport::Usb => Some(1),
                    },
                    move |i| {
                        on_event.send(FormEvent::TransportChanged(if i == 0 {
                            PasskeyTransport::Hybrid
                        } else {
                            PasskeyTransport::Usb
                        }))
                    },
                ),
                settings,
            ))
            .spacing(16.0)
            .into(),
            WizardPage::Device => {
                let enabled = state.local_auth();
                let toggle = ToggleSwitch::new(enabled)
                    .automation_id("profile-setup-local-auth")
                    .automation_name(ui_text::SETUP_LOCAL_AUTH)
                    .on_content(ui_text::SETUP_LOCAL_AUTH)
                    .off_content(ui_text::SETUP_LOCAL_AUTH)
                    .on_toggled(move |value| {
                        if value != enabled {
                            on_event.send(FormEvent::LocalAuthenticationToggled);
                        }
                    });
                let help = text_block(ui_text::SETUP_AUTH_WINDOWS)
                    .foreground(ThemeRef::SecondaryText)
                    .wrap();
                vstack((vstack((toggle, help)).spacing(4.0), settings))
                    .spacing(14.0)
                    .into()
            }
            _ => Element::Empty,
        };
        vstack((
            text_block(state.guidance())
                .wrap()
                .foreground(ThemeRef::SecondaryText),
            border(page).with_key(format!("{:?}", state.page())),
            cancelled,
            error,
        ))
        .spacing(14.0)
        .into()
    }
}
