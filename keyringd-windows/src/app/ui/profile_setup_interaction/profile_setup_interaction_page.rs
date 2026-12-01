use crate::app::ui::qr_prompt_window::PasskeyInteractionView;
use keyringd_ui_core::key_operation::KeyOperationEvent;
use keyringd_ui_core::profile_setup_window::ProfileSetupEvent;
use keyringd_ui_core::profile_setup_window::ProfileSetupInteractionPresentation;
use keyringd_ui_core::qr_prompt_window::HybridQrPresentation;
use keyringd_ui_core::runtime::UiEventTarget;
use windows_reactor::{AccessibilityExt, Element, text_block, vstack};

pub(crate) struct ProfileSetupInteractionPage;
impl ProfileSetupInteractionPage {
    pub(crate) fn render(
        interaction: &ProfileSetupInteractionPresentation,
        on_event: UiEventTarget<ProfileSetupEvent>,
    ) -> Element {
        use ProfileSetupInteractionPresentation as Presentation;
        if interaction.is_hidden() {
            return Element::Empty;
        }
        let cancelling = interaction.is_cancelling();
        let heading = text_block(if cancelling {
            interaction.title()
        } else {
            interaction.stage_title()
        })
        .semibold()
        .wrap();
        let heading = heading.automation_id("profile-setup-progress-heading");
        let content = match interaction {
            Presentation::SecurityKeyPin { request_id, .. } => {
                let request_id = *request_id;
                crate::app::ui::pin_prompt_window::PinPromptView::render(
                    &interaction
                        .pin_prompt()
                        .expect("PIN screen carries a PIN prompt"),
                    request_id,
                    false,
                    on_event.map(move |command| ProfileSetupEvent::PinCompleted {
                        request_id,
                        command,
                    }),
                )
            }
            Presentation::HybridQr(prompt) => {
                let presentation = HybridQrPresentation::new(
                    &prompt.value,
                    &prompt.context,
                    prompt.security_key_available,
                    prompt.unavailable,
                );
                let operation_id = prompt.operation_id;
                PasskeyInteractionView::render(
                    &presentation,
                    operation_id,
                    UiEventTarget::new(move |event| match event {
                        KeyOperationEvent::UseSecurityKeyRequested => {
                            on_event.send(ProfileSetupEvent::UseSecurityKeyRequested(operation_id));
                        }
                        event => event.reject(),
                    }),
                )
            }
            Presentation::WaitingForAuthenticator { .. }
            | Presentation::AuthenticatorPrompt { .. } => vstack((
                text_block(interaction.title()).semibold().wrap(),
                text_block(interaction.description()).wrap(),
            ))
            .spacing(12.0)
            .into(),
            Presentation::Preparing { .. } | Presentation::Cancelling | Presentation::Hidden => {
                Element::Empty
            }
        };
        vstack((
            heading,
            text_block(if cancelling {
                interaction.description()
            } else {
                interaction.stage_description()
            })
            .wrap(),
            content,
        ))
        .spacing(12.0)
        .into()
    }
}
