use windows_reactor::{Element, text_block};

use keyringd_ui_core::profile_setup_window::RoamingKeySelection;
use keyringd_ui_core::{profile_setup_window::ProfileSetupEvent, runtime::UiEventTarget};
use windows_reactor::{AccessibilityExt, vstack};

pub(super) struct RoamingKeySelectionPage;

impl RoamingKeySelectionPage {
    pub(super) fn render(
        selection: &RoamingKeySelection,
        description: &'static str,
        events: UiEventTarget<ProfileSetupEvent>,
    ) -> Element {
        vstack((
            text_block(description).wrap(),
            super::choice_group::choice_group(
                "profile-setup-passkey-candidates",
                selection
                    .labels()
                    .iter()
                    .map(|candidate| (candidate.as_str(), "")),
                Some(selection.selected_index()),
                move |index| events.send(ProfileSetupEvent::RoamingKeyChoiceChanged(index)),
            ),
        ))
        .spacing(12.0)
        .automation_id("profile-setup-passkey-selection")
        .into()
    }
}
