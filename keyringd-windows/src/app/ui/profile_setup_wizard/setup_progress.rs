use keyringd_ui_core::profile_setup_window::{ProfileSetupWindowState, StepStatus};
use windows_reactor::{
    AccessibilityExt, BackgroundExt, Element, HorizontalAlignment, LayoutExt, PaddingExt,
    TextStyleExt, ThemeRef, Thickness, VerticalAlignment, border, hstack, text_block, vstack,
};

pub(super) fn render(state: &ProfileSetupWindowState) -> Element {
    let [first, second, third] = state.steps();
    border(vstack((
        row(1, first),
        connector(),
        row(2, second),
        connector(),
        row(3, third),
    )))
    .width(196.0)
    .padding(Thickness::xy(24.0, 12.0))
    .margin(Thickness::xy(0.0, 20.0))
    .border_brush(ThemeRef::DividerStroke)
    .border_thickness(Thickness {
        left: 0.0,
        top: 0.0,
        right: 1.0,
        bottom: 0.0,
    })
    .into()
}

fn connector() -> Element {
    border(Element::Empty)
        .horizontal_alignment(HorizontalAlignment::Left)
        .margin(Thickness {
            left: 12.0,
            top: 4.0,
            right: 0.0,
            bottom: 4.0,
        })
        .height(32.0)
        .width(1.0)
        .background(ThemeRef::DividerStroke)
        .into()
}

fn row(number: usize, (title, status): (&str, StepStatus)) -> Element {
    let glyph = match status {
        StepStatus::Completed => text_block("✓")
            .semibold()
            .font_size(16.0)
            .foreground(ThemeRef::AccentText),
        StepStatus::Current => text_block(number.to_string())
            .semibold()
            .foreground(ThemeRef::custom("TextOnAccentFillColorPrimaryBrush")),
        StepStatus::Upcoming => text_block(number.to_string()).foreground(ThemeRef::SecondaryText),
    };
    let marker = border(
        glyph
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center),
    )
    .height(25.0)
    .width(25.0)
    .corner_radius(12.5);
    let marker = match status {
        StepStatus::Completed => marker,
        StepStatus::Current => marker.background(ThemeRef::Accent),
        StepStatus::Upcoming => marker
            .border_brush(ThemeRef::TertiaryText)
            .border_thickness(Thickness::uniform(1.0)),
    };
    let label = text_block(title).vertical_alignment(VerticalAlignment::Center);
    let label = match status {
        StepStatus::Current => label.semibold(),
        StepStatus::Upcoming => label.foreground(ThemeRef::SecondaryText),
        StepStatus::Completed => label,
    };
    hstack((marker, label))
        .spacing(12.0)
        .automation_name(format!("{title}, {}", status.description()))
        .into()
}
