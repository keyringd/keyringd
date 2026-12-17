use super::ProfileSetupControls;
use crate::app::ui::Layout;
use keyringd_ui_core::profile_setup_window::{ProfileSetupWindowState, StepStatus};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSColor, NSFont, NSImage, NSImageScaling,
    NSImageSymbolConfiguration, NSImageView, NSTextField, NSView,
};
use objc2_foundation::NSString;

pub(super) struct SetupProgress {
    markers: [Retained<NSImageView>; 3],
    labels: [Retained<NSTextField>; 3],
}

impl SetupProgress {
    pub(super) fn new(content: &NSView, mtm: MainThreadMarker) -> Self {
        let separator = |left: f64, top: f64| {
            let line = NSBox::new(mtm);
            line.setBoxType(NSBoxType::Separator);
            content.addSubview(&line);
            Layout::prepare(&line);
            Layout::width(&line, 1.0);
            line.topAnchor()
                .constraintEqualToAnchor_constant(&content.topAnchor(), top)
                .setActive(true);
            line.leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), left)
                .setActive(true);
            line
        };
        separator(180.0, 20.0)
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&content.bottomAnchor(), -20.0)
            .setActive(true);
        let config = NSImageSymbolConfiguration::configurationWithPointSize_weight(21.0, 0.0);
        let markers = std::array::from_fn(|i| {
            let top = 32.0 + i as f64 * 56.0;
            if i > 0 {
                Layout::height(&separator(35.0, top - 30.0), 28.0);
            }
            let icon = NSImageView::new(mtm);
            icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
            icon.setSymbolConfiguration(Some(&config));
            content.addSubview(&icon);
            Layout::prepare(&icon);
            Layout::width(&icon, 24.0);
            Layout::height(&icon, 24.0);
            icon.topAnchor()
                .constraintEqualToAnchor_constant(&content.topAnchor(), top)
                .setActive(true);
            icon.leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), 24.0)
                .setActive(true);
            icon
        });
        let labels = std::array::from_fn(|i| {
            let label = ProfileSetupControls::label("", 13.0, false, mtm);
            content.addSubview(&label);
            Layout::prepare(&label);
            label
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&markers[i].trailingAnchor(), 8.0)
                .setActive(true);
            label
                .centerYAnchor()
                .constraintEqualToAnchor(&markers[i].centerYAnchor())
                .setActive(true);
            label
        });
        Self { markers, labels }
    }

    pub(super) fn render(&self, state: &ProfileSetupWindowState) {
        for (i, (title, status)) in state.steps().into_iter().enumerate() {
            let symbol = match status {
                StepStatus::Completed => "checkmark".to_owned(),
                StepStatus::Current => format!("{}.circle.fill", i + 1),
                StepStatus::Upcoming => format!("{}.circle", i + 1),
            };
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(&symbol),
                None,
            );
            self.markers[i].setImage(image.as_deref());
            let tint = if status == StepStatus::Upcoming {
                NSColor::secondaryLabelColor()
            } else {
                NSColor::controlAccentColor()
            };
            self.markers[i].setContentTintColor(Some(&tint));
            let label = &self.labels[i];
            label.setStringValue(&NSString::from_str(title));
            label.setAccessibilityLabel(Some(&NSString::from_str(&format!(
                "{title}, {}",
                status.description()
            ))));
            let font = if status == StepStatus::Current {
                NSFont::boldSystemFontOfSize(13.0)
            } else {
                NSFont::systemFontOfSize(13.0)
            };
            let color = if status == StepStatus::Upcoming {
                NSColor::secondaryLabelColor()
            } else {
                NSColor::labelColor()
            };
            label.setFont(Some(&font));
            label.setTextColor(Some(&color));
        }
    }
}
