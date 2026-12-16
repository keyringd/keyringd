use super::{ProfileSetupActionTarget, ProfileSetupEvent};
use keyringd_ui_core::runtime::UiEventTarget;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions, NSBox, NSBoxType, NSButton, NSColor, NSFont,
    NSLayoutAttribute, NSLineBreakMode, NSStackView, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString};

pub(crate) struct ProfileSetupControls;
impl ProfileSetupControls {
    pub(crate) fn label(
        text: &str,
        size: f64,
        bold: bool,
        mtm: MainThreadMarker,
    ) -> Retained<NSTextField> {
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
        let font = if bold {
            NSFont::boldSystemFontOfSize(size)
        } else {
            NSFont::systemFontOfSize(size)
        };
        label.setFont(Some(&font));
        if !bold {
            label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        }
        label
    }

    pub(crate) fn stack(
        views: &[&NSView],
        orientation: NSUserInterfaceLayoutOrientation,
        mtm: MainThreadMarker,
    ) -> Retained<NSStackView> {
        let stack = NSStackView::stackViewWithViews(&NSArray::from_slice(views), mtm);
        stack.setOrientation(orientation);
        stack.setAlignment(
            if orientation == NSUserInterfaceLayoutOrientation::Vertical {
                NSLayoutAttribute::Leading
            } else {
                NSLayoutAttribute::CenterY
            },
        );
        stack
    }

    // Keep the native buttons as siblings so AppKit handles arrow keys and
    // mutual exclusion. The description belongs to the same click target.
    pub(super) fn choice_group(
        rows: &[(&NSButton, &str)],
        row_height: f64,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let width = 480.0;
        let height = row_height * rows.len() as f64;
        let group = NSView::new(mtm);
        group.setFrameSize(NSSize::new(width, height));
        let background = NSBox::new(mtm);
        background.setBoxType(NSBoxType::Primary);
        background.setTitlePosition(NSTitlePosition::NoTitle);
        background.setFrame(group.bounds());
        background.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        group.addSubview(&background);
        for (index, &(button, help)) in rows.iter().enumerate() {
            let y = height - row_height * (index + 1) as f64;
            if index != 0 {
                let line = NSBox::new(mtm);
                line.setBoxType(NSBoxType::Separator);
                line.setFrame(NSRect::new(
                    NSPoint::new(4.0, y + row_height),
                    NSSize::new(width - 8.0, 1.0),
                ));
                line.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
                group.addSubview(&line);
            }
            if !help.is_empty() {
                // A multiline NSButton title aligns the indicator with the first
                // line. Center both the text block and the native radio in the row.
                let title = button.title();
                let name = NSTextField::labelWithString(&title, mtm);
                let description = Self::label(help, 12.0, false, mtm);
                let labels = Self::stack(
                    &[&name, &description],
                    NSUserInterfaceLayoutOrientation::Vertical,
                    mtm,
                );
                labels.setSpacing(2.0);
                group.addSubview(&labels);
                labels.setTranslatesAutoresizingMaskIntoConstraints(false);
                labels
                    .leadingAnchor()
                    .constraintEqualToAnchor_constant(&group.leadingAnchor(), 38.0)
                    .setActive(true);
                labels
                    .trailingAnchor()
                    .constraintEqualToAnchor_constant(&group.trailingAnchor(), -12.0)
                    .setActive(true);
                labels
                    .centerYAnchor()
                    .constraintEqualToAnchor_constant(
                        &group.topAnchor(),
                        (index as f64 + 0.5) * row_height,
                    )
                    .setActive(true);
                description
                    .widthAnchor()
                    .constraintEqualToAnchor(&labels.widthAnchor())
                    .setActive(true);
                button.setTitle(&NSString::from_str(""));
                button.setAccessibilityTitle(Some(&title));
                button.setAccessibilityHelp(Some(&NSString::from_str(help)));
            } else {
                button.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
                button.setToolTip(Some(&button.title()));
            }
            button.setFrame(NSRect::new(
                NSPoint::new(12.0, y),
                NSSize::new(width - 24.0, row_height),
            ));
            button.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
            group.addSubview(button);
        }
        group
    }

    pub(crate) fn radio(
        title: &str,
        identifier: &str,
        event: ProfileSetupEvent,
        events: UiEventTarget<ProfileSetupEvent>,
        mtm: MainThreadMarker,
    ) -> (Retained<NSButton>, Retained<ProfileSetupActionTarget>) {
        let target = ProfileSetupActionTarget::new(mtm, events, event);
        let button = unsafe {
            NSButton::radioButtonWithTitle_target_action(
                &NSString::from_str(title),
                Some(&target),
                Some(sel!(performAction:)),
                mtm,
            )
        };
        button.setAccessibilityIdentifier(Some(&NSString::from_str(identifier)));
        (button, target)
    }
}
