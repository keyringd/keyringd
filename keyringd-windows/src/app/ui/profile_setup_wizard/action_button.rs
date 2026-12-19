use windows_reactor::{Button, LayoutExt, PaddingExt, Thickness, button};

pub(super) fn action_button(label: &str) -> Button {
    button(label).min_width(96.0).padding(Thickness {
        left: 16.0,
        right: 16.0,
        top: 5.0,
        bottom: 6.0,
    })
}
