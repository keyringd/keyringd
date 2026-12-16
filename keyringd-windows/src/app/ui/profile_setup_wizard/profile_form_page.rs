use keyringd_core::application::{PasskeyTransport, RoamingKeyChoice};
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;
use keyringd_ui_core::profile_setup_window::WizardPage;
use keyringd_ui_core::text as ui_text;
use windows_reactor::{KeyExt, ToggleSwitch};

use keyringd_ui_core::runtime::UiEventTarget;

use windows_reactor::{Element, LayoutExt, ThemeRef, border, text_block};

use keyringd_ui_core::profile_setup_window::ProfileSetupEvent as FormEvent;
use keyringd_ui_core::profile_setup_window::ProfileSetupWindowState;

use windows_reactor::{
    AccessibilityExt, ElementRef, ElementRefExt, Expander, InfoBar, InfoBarSeverity, RadioButtons,
    TextBoxHandle, TextStyleExt, text_box, vstack,
};

pub(crate) struct ProfileFormPage;

impl ProfileFormPage {
    pub(crate) fn render(
        state: &ProfileSetupWindowState,
        name_input: ElementRef<TextBoxHandle>,
        on_event: UiEventTarget<FormEvent>,
    ) -> Element {
        let advanced_settings = state.advanced_settings();
        let name_event = on_event.clone();
        let format_event = on_event.clone();
        let expanded_event = on_event.clone();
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
            WizardPage::Intent => RadioButtons::new([
                ui_text::PROFILE_SETUP_CREATE_CHOICE,
                ui_text::PROFILE_SETUP_EXISTING_CHOICE,
            ])
            .automation_id("profile-setup-passkey-choice")
            .selected_index(if !state.intent_selected() {
                -1
            } else if state.roaming_key() == RoamingKeyChoice::CreateNew {
                0
            } else {
                1
            })
            .on_selection_changed(move |index| {
                if index < 0 {
                    return;
                }
                choice_event.send(FormEvent::RoamingKeyChanged(if index == 0 {
                    RoamingKeyChoice::CreateNew
                } else {
                    RoamingKeyChoice::Existing
                }));
            })
            .into(),
            WizardPage::Source => {
                let ca = on_event.clone();
                let expanded = state.ca_expanded();
                let details: Element = if state.show_ca() {
                    Expander::new(
                        RadioButtons::new([
                            format!(
                                "{}\n{}",
                                ui_text::SETUP_CA_DEFAULT,
                                ui_text::SETUP_CA_DEFAULT_HELP
                            ),
                            format!(
                                "{}\n{}",
                                ui_text::SETUP_CA_P384,
                                ui_text::SETUP_CA_P384_HELP
                            ),
                        ])
                        .header(ui_text::SETUP_CA)
                        .selected_index(i32::from(state.ca_p384()))
                        .automation_id("profile-setup-ca-format")
                        .on_selection_changed(move |i| {
                            if i >= 0 {
                                ca.send(FormEvent::CaP384Changed(i == 1));
                            }
                        }),
                    )
                    .header(state.advanced_label())
                    .expanded(expanded)
                    .automation_id("profile-setup-ca-settings")
                    .on_expanding(move |open| {
                        if open != expanded {
                            expanded_event.send(FormEvent::AdvancedSettingsToggled);
                        }
                    })
                    .into()
                } else {
                    Element::Empty
                };
                vstack((
                    RadioButtons::new([ui_text::SETUP_PHONE, ui_text::SETUP_USB])
                        .automation_id("profile-setup-location")
                        .selected_index(match state.transport() {
                            PasskeyTransport::Automatic => -1,
                            PasskeyTransport::Hybrid => 0,
                            PasskeyTransport::Usb => 1,
                        })
                        .on_selection_changed(move |i| {
                            if i >= 0 {
                                on_event.send(FormEvent::TransportChanged(if i == 0 {
                                    PasskeyTransport::Hybrid
                                } else {
                                    PasskeyTransport::Usb
                                }));
                            }
                        }),
                    details,
                ))
                .spacing(16.0)
                .into()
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
                let settings = Expander::new(
                    vstack((
                        text_block(ui_text::PROFILE_SETUP_SIGNATURE_FORMAT).semibold(),
                        text_block(ui_text::PROFILE_SETUP_SIGNATURE_DESCRIPTION),
                        RadioButtons::new([
                            ui_text::PROFILE_SETUP_ECDSA_CHOICE,
                            ui_text::PROFILE_SETUP_ECDSA_P384_CHOICE,
                            ui_text::PROFILE_SETUP_SECURITY_KEY_CHOICE,
                        ])
                        .automation_id("profile-setup-signature-format")
                        .selected_index(match state.signature_algorithm() {
                            SshSignatureAlgorithm::EcdsaSha2NistP256 => 0,
                            SshSignatureAlgorithm::EcdsaSha2NistP384 => 1,
                            _ => 2,
                        })
                        .on_selection_changed(move |index| {
                            if index < 0 {
                                return;
                            }
                            format_event.send(FormEvent::SignatureAlgorithmChanged(match index {
                                0 => SshSignatureAlgorithm::EcdsaSha2NistP256,
                                1 => SshSignatureAlgorithm::EcdsaSha2NistP384,
                                _ => SshSignatureAlgorithm::SkEcdsaSha2NistP256,
                            }))
                        }),
                    ))
                    .spacing(10.0),
                )
                .header(state.advanced_label())
                .automation_id("profile-setup-advanced-settings")
                .expanded(advanced_settings)
                .on_expanding(move |expanded| {
                    if expanded != advanced_settings {
                        expanded_event.send(FormEvent::AdvancedSettingsToggled);
                    }
                });
                let help =
                    "Use Windows Security to approve each signature with this computer’s TPM key.";
                vstack((text_block(help).wrap(), toggle, settings))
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
