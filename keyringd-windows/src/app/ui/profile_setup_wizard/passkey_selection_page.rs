use keyringd_ui_core::text as ui_text;

use windows_reactor::{Element, text_block};

use keyringd_ui_core::profile_setup_window::PasskeyCredentialSelection;
use keyringd_ui_core::{profile_setup_window::ProfileSetupEvent, runtime::UiEventTarget};
use windows_reactor::{AccessibilityExt, vstack};

pub(super) struct PasskeySelectionPage;

impl PasskeySelectionPage {
    pub(super) fn render(
        selection: PasskeyCredentialSelection,
        events: UiEventTarget<ProfileSetupEvent>,
    ) -> Element {
        vstack((
            text_block(ui_text::PROFILE_SETUP_CHOOSE_PASSKEY_DESCRIPTION).wrap(),
            super::choice_group::choice_group(
                "profile-setup-passkey-candidates",
                selection
                    .candidates()
                    .iter()
                    .map(|candidate| (candidate.label(), "")),
                Some(selection.selected_index()),
                move |index| events.send(ProfileSetupEvent::CredentialChoiceChanged(index)),
            ),
        ))
        .spacing(12.0)
        .automation_id("profile-setup-passkey-selection")
        .into()
    }
}
