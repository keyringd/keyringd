use super::ProfileSetupControls;
use super::{PasskeyNotFoundChoice, ProfileSetupActionTarget, ProfileSetupEvent};
use crate::app::ui::Layout;
use keyringd_ui_core::text as ui_text;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSButton, NSControlStateValueOff, NSControlStateValueOn, NSView};

use keyringd_ui_core::runtime::UiEventTarget;

pub(crate) struct PasskeyNotFoundPage {
    root: Retained<NSView>,
    try_another: Retained<NSButton>,
    create_new_passkey: Retained<NSButton>,
    _targets: Vec<Retained<ProfileSetupActionTarget>>,
}
impl PasskeyNotFoundPage {
    pub(crate) fn new(
        parent: &NSView,
        events: UiEventTarget<ProfileSetupEvent>,
        mtm: MainThreadMarker,
    ) -> Self {
        let (try_another, another_target) = ProfileSetupControls::radio(
            ui_text::PROFILE_SETUP_TRY_ANOTHER_DEVICE,
            "profile-setup.try-another-device",
            ProfileSetupEvent::PasskeyNotFoundChoiceChanged(
                PasskeyNotFoundChoice::TryAnotherDevice,
            ),
            events.clone(),
            mtm,
        );
        let (create_new_passkey, new_target) = ProfileSetupControls::radio(
            ui_text::PROFILE_SETUP_CREATE_INSTEAD,
            "profile-setup.create-new-passkey-instead",
            ProfileSetupEvent::PasskeyNotFoundChoiceChanged(
                PasskeyNotFoundChoice::CreateNewPasskey,
            ),
            events.clone(),
            mtm,
        );
        let targets = vec![another_target, new_target];
        let rows = ProfileSetupControls::choice_group(
            &[
                (&try_another, ui_text::PROFILE_SETUP_TRY_ANOTHER_DESCRIPTION),
                (
                    &create_new_passkey,
                    ui_text::PROFILE_SETUP_CREATE_INSTEAD_DESCRIPTION,
                ),
            ],
            56.0,
            mtm,
        );
        Layout::height(&rows, rows.frame().size.height);
        parent.addSubview(&rows);
        Layout::pin_top(&rows, parent);

        Self {
            root: rows,
            try_another,
            create_new_passkey,
            _targets: targets,
        }
    }
    pub(crate) fn view(&self) -> &NSView {
        &self.root
    }
    pub(crate) fn render(&self, choice: PasskeyNotFoundChoice) {
        self.try_another
            .setState(if choice == PasskeyNotFoundChoice::TryAnotherDevice {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
        self.create_new_passkey
            .setState(if choice == PasskeyNotFoundChoice::CreateNewPasskey {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
    }
}
