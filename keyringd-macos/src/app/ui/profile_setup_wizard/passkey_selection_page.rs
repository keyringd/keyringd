use super::{
    PasskeyCredentialSelection, ProfileSetupActionTarget, ProfileSetupControls, ProfileSetupEvent,
};
use crate::app::ui::Layout;
use keyringd_core::application::PasskeyCredentialCandidate;
use keyringd_ui_core::runtime::UiEventTarget;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions, NSBorderType, NSButton, NSControlStateValueOff,
    NSControlStateValueOn, NSLayoutConstraint, NSLayoutPriorityDefaultHigh, NSScrollView, NSView,
};
use std::cell::RefCell;

struct CandidateRow {
    candidate: PasskeyCredentialCandidate,
    button: Retained<NSButton>,
    _target: Retained<ProfileSetupActionTarget>,
}

pub(crate) struct PasskeySelectionPage {
    container: Retained<NSScrollView>,
    list_height: Retained<NSLayoutConstraint>,
    events: UiEventTarget<ProfileSetupEvent>,
    rows: RefCell<Vec<CandidateRow>>,
}

impl PasskeySelectionPage {
    pub(crate) fn new(
        parent: &NSView,
        events: UiEventTarget<ProfileSetupEvent>,
        mtm: MainThreadMarker,
    ) -> Self {
        let container = NSScrollView::new(mtm);
        container.setHasVerticalScroller(true);
        container.setAutohidesScrollers(true);
        container.setHasHorizontalScroller(false);
        container.setDrawsBackground(false);
        container.setBorderType(NSBorderType::NoBorder);
        container.setAccessibilityLabel(Some(&objc2_foundation::NSString::from_str(
            keyringd_ui_core::text::PROFILE_SETUP_PASSKEYS,
        )));
        parent.addSubview(&container);
        Layout::pin_top(&container, parent);
        container
            .bottomAnchor()
            .constraintLessThanOrEqualToAnchor(&parent.bottomAnchor())
            .setActive(true);
        let list_height = container.heightAnchor().constraintEqualToConstant(0.0);
        list_height.setPriority(NSLayoutPriorityDefaultHigh);
        list_height.setActive(true);
        Self {
            container,
            list_height,
            events,
            rows: RefCell::default(),
        }
    }

    pub(crate) fn view(&self) -> &NSView {
        &self.container
    }

    pub(crate) fn render(&self, selection: &PasskeyCredentialSelection) {
        let mut rows = self.rows.borrow_mut();
        let changed = !rows.iter().map(|r| &r.candidate).eq(selection.candidates());
        if changed {
            let mtm = self.container.mtm();
            *rows = selection
                .candidates()
                .iter()
                .enumerate()
                .map(|(index, candidate)| {
                    let (button, target) = ProfileSetupControls::radio(
                        candidate.label(),
                        &format!("profile-setup.credential.{index}"),
                        ProfileSetupEvent::CredentialChoiceChanged(index),
                        self.events.clone(),
                        mtm,
                    );
                    CandidateRow {
                        candidate: candidate.clone(),
                        button,
                        _target: target,
                    }
                })
                .collect();
            let buttons = rows.iter().map(|r| (&*r.button, "")).collect::<Vec<_>>();
            let group = ProfileSetupControls::choice_group(&buttons, 44.0, mtm);
            self.list_height.setConstant(group.frame().size.height);
            group.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
            self.container.setDocumentView(Some(&group));
            self.container.layoutSubtreeIfNeeded();
            let mut size = group.frame().size;
            size.width = self.container.contentSize().width;
            group.setFrameSize(size);
        }
        for (index, row) in rows.iter().enumerate() {
            row.button.setState(if index == selection.selected_index() {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
        }
        if let Some(row) = rows.get(selection.selected_index()) {
            if changed && let Some(window) = self.container.window() {
                window.makeFirstResponder(Some(&row.button));
            }
            row.button.scrollRectToVisible(row.button.bounds());
        }
    }
}
