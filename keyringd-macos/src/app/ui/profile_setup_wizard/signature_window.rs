use super::{ProfileSetupActionTarget, ProfileSetupControls, ProfileSetupEvent};
use keyringd_ui_core::profile_setup_window::SignatureSettings;
use keyringd_ui_core::runtime::UiEventTarget;
use keyringd_ui_core::text;
use objc2::rc::Retained;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSButton, NSControlStateValueOff, NSControlStateValueOn,
    NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

pub(super) struct SignatureWindow {
    sheet: Retained<NSWindow>,
    radios: Vec<Retained<NSButton>>,
    _targets: Vec<Retained<ProfileSetupActionTarget>>,
}
impl SignatureWindow {
    pub(super) fn new(
        parent: &NSWindow,
        options: SignatureSettings,
        events: UiEventTarget<ProfileSetupEvent>,
    ) -> Self {
        let mtm = parent.mtm();
        let mut targets = Vec::new();
        let width = 490.0;
        let description_height = if options.description().is_empty() {
            0.0
        } else {
            38.0
        };
        let rows_height = 70.0 * options.choices().len() as f64;
        let height = rows_height + 128.0 + description_height;
        let sheet = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height)),
                NSWindowStyleMask::Titled,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { sheet.setReleasedWhenClosed(false) };
        sheet.setTitle(&NSString::from_str(text::PROFILE_SETUP_ADVANCED_TITLE));
        let content = sheet.contentView().expect("sheet content view");
        let heading = ProfileSetupControls::label(options.title(), 16.0, true, mtm);
        heading.setFrame(NSRect::new(
            NSPoint::new(22.0, height - 42.0),
            NSSize::new(width - 44.0, 22.0),
        ));
        content.addSubview(&heading);
        if description_height > 0.0 {
            let description = ProfileSetupControls::label(options.description(), 13.0, false, mtm);
            description.setFrame(NSRect::new(
                NSPoint::new(22.0, height - 84.0),
                NSSize::new(width - 44.0, description_height),
            ));
            content.addSubview(&description);
        }
        let mut radios = Vec::new();
        for (i, &(title, _)) in options.choices().iter().enumerate() {
            let identifier = match options {
                SignatureSettings::Ca { .. } => {
                    ["profile-setup.ca-p256", "profile-setup.ca-p384"][i]
                }
                SignatureSettings::Device { .. } => [
                    "profile-setup.ecdsa-format",
                    "profile-setup.ecdsa-p384-format",
                    "profile-setup.sk-format",
                ][i],
            };

            let (button, target) = ProfileSetupControls::radio(
                title,
                identifier,
                ProfileSetupEvent::SignatureChoiceChanged(i),
                events.clone(),
                mtm,
            );
            targets.push(target);
            radios.push(button);
        }
        let rows = radios
            .iter()
            .zip(options.choices())
            .map(|(button, (_, help))| (&**button, *help))
            .collect::<Vec<_>>();
        let group = ProfileSetupControls::choice_group(&rows, 70.0, mtm);
        group.setFrame(NSRect::new(
            NSPoint::new(22.0, 60.0),
            NSSize::new(width - 44.0, rows_height),
        ));
        content.addSubview(&group);
        for (title, id, action, key, x) in [
            (
                "OK",
                "profile-setup.apply",
                ProfileSetupEvent::SignatureSettingsApplied,
                "\r",
                width - 106.0,
            ),
            (
                text::CANCEL,
                "profile-setup.dismiss-settings",
                ProfileSetupEvent::SignatureSettingsCancelled,
                "\u{1b}",
                width - 198.0,
            ),
        ] {
            let target = ProfileSetupActionTarget::new(mtm, events.clone(), action);
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(title),
                    Some(&target),
                    Some(sel!(performAction:)),
                    mtm,
                )
            };
            button.setAccessibilityIdentifier(Some(&NSString::from_str(id)));
            button.setKeyEquivalent(&NSString::from_str(key));
            button.setFrame(NSRect::new(NSPoint::new(x, 14.0), NSSize::new(90.0, 32.0)));
            content.addSubview(&button);
            targets.push(target);
        }

        parent.beginSheet_completionHandler(&sheet, None);
        Self {
            sheet,
            radios,
            _targets: targets,
        }
    }
    pub(super) fn render(&self, options: SignatureSettings) {
        for (i, button) in self.radios.iter().enumerate() {
            button.setState(if i == options.selected() {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
        }
    }
    pub(super) fn close(self) {
        if let Some(parent) = self.sheet.sheetParent() {
            parent.endSheet(&self.sheet);
        }
    }
}
