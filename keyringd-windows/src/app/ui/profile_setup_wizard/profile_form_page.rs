use keyringd_core::application::{RoamingKeyChoice, RoamingKeyLocation};
use keyringd_ui_core::profile_setup_window::UsbKeyMethod;
use keyringd_ui_core::profile_setup_window::WizardPage;
use keyringd_ui_core::text as ui_text;
use windows_reactor::{KeyExt, ToggleSwitch};

use keyringd_ui_core::runtime::UiEventTarget;

use windows_reactor::{Element, LayoutExt, ThemeRef, border, text_block};

use keyringd_ui_core::profile_setup_window::ProfileSetupEvent as FormEvent;
use keyringd_ui_core::profile_setup_window::ProfileSetupWindowState;

use windows_reactor::{
    AccessibilityExt, ElementRef, ElementRefExt, InfoBar, InfoBarSeverity, TextBoxHandle,
    TextStyleExt, text_box, vstack,
};

pub(crate) struct ProfileFormPage;

impl ProfileFormPage {
    pub(crate) fn render(
        state: &ProfileSetupWindowState,
        name_input: ElementRef<TextBoxHandle>,
        on_event: UiEventTarget<FormEvent>,
    ) -> Element {
        let name_event = on_event.clone();
        let choice_event = on_event.clone();
        let cancelled: Element = if state.cancelled() {
            text_block(ui_text::PROFILE_SETUP_CANCELLED)
                .automation_id("profile-setup-cancelled")
                .wrap()
                .into()
        } else {
            border(text_block("")).height(0.0).into()
        };
        let notice: Element = state
            .notice()
            .filter(|notice| notice.is_error() || notice.is_warning())
            .map(|notice| {
                let message = notice.message();
                InfoBar::new(message)
                    .automation_id("profile-setup-notice")
                    .automation_name(message)
                    .severity(if notice.is_warning() {
                        InfoBarSeverity::Warning
                    } else {
                        InfoBarSeverity::Error
                    })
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
            WizardPage::UsbMethod => super::choice_group::choice_group(
                "profile-setup-usb-method",
                [ui_text::SETUP_USB_PASSKEY, ui_text::SETUP_USB_PIV],
                Some(usize::from(state.using_piv())),
                move |index| {
                    on_event.send(FormEvent::UsbMethodSelected(if index == 1 {
                        UsbKeyMethod::Piv
                    } else {
                        UsbKeyMethod::Passkey
                    }))
                },
            ),
            WizardPage::Source => super::choice_group::choice_group(
                "profile-setup-location",
                [ui_text::SETUP_PHONE, ui_text::SETUP_USB],
                match state.location() {
                    RoamingKeyLocation::PhoneOrTablet => Some(0),
                    RoamingKeyLocation::SecurityKey => Some(1),
                },
                move |i| {
                    on_event.send(FormEvent::LocationChanged(if i == 0 {
                        RoamingKeyLocation::PhoneOrTablet
                    } else {
                        RoamingKeyLocation::SecurityKey
                    }))
                },
            ),
            WizardPage::PhonePreparation => {
                use windows_reactor::{GridChildExt, GridLength, grid};
                let rows = ui_text::SETUP_PHONE_INSTRUCTIONS
                    .into_iter()
                    .zip(["\u{E702}", "\u{ED14}", "\u{E8EA}"])
                    .map(|((title, description), glyph)| {
                        let labels = vstack((
                            text_block(title).semibold().wrap(),
                            text_block(description)
                                .wrap()
                                .foreground(ThemeRef::SecondaryText),
                        ))
                        .spacing(4.0);
                        Element::from(
                            grid((
                                text_block(glyph)
                                    .font_family("Segoe MDL2 Assets")
                                    .font_size(22.0)
                                    .foreground(ThemeRef::AccentText),
                                border(labels).grid_column(1),
                            ))
                            .columns([GridLength::Pixel(40.0), GridLength::STAR]),
                        )
                    })
                    .collect::<Vec<_>>();
                vstack(rows).spacing(24.0).into()
            }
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
                vstack((toggle, help)).spacing(4.0).into()
            }
            _ => Element::Empty,
        };
        vstack((
            text_block(state.guidance())
                .wrap()
                .foreground(ThemeRef::SecondaryText),
            state
                .question()
                .map(|question| Element::from(text_block(question).semibold().wrap()))
                .unwrap_or(Element::Empty),
            border(page).with_key(format!("{:?}", state.page())),
            cancelled,
            notice,
        ))
        .spacing(14.0)
        .into()
    }
}
