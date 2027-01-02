use windows_reactor::{
    AccessibilityExt, BackgroundExt, Color, Element, HorizontalAlignment, InputExt, LayoutExt,
    PaddingExt, RadioButton, TextStyleExt, ThemeRef, Thickness, VerticalAlignment, border, grid,
    scroll_viewer, text_block, vstack,
};

pub(super) fn choice_group<'a>(
    id: &'static str,
    choices: impl IntoIterator<Item = (&'a str, &'a str)>,
    selected: Option<usize>,
    on_select: impl Fn(usize) + Clone + 'static,
) -> Element {
    let mut rows: Vec<Element> = Vec::new();
    for (index, (title, help)) in choices.into_iter().enumerate() {
        if index != 0 {
            rows.push(
                border(Element::Empty)
                    .height(1.0)
                    .background(ThemeRef::CardStroke)
                    .into(),
            );
        }
        // WinUI's string RadioButton content clips long descriptions. Let the
        // wrapping text measure the row. Stretching a WinUI radio vertically
        // leaves its glyph at the top, so center it at its native height.
        let description: Element = if help.is_empty() {
            Element::Empty
        } else {
            text_block(help)
                .foreground(ThemeRef::SecondaryText)
                .wrap()
                .into()
        };
        let text = vstack((text_block(title).wrap(), description))
            .spacing(2.0)
            .margin(Thickness {
                left: 32.0,
                top: 10.0,
                right: 4.0,
                bottom: 10.0,
            })
            .vertical_alignment(VerticalAlignment::Center);
        let tap = on_select.clone();
        let hit_area = border(text)
            .min_height(44.0)
            .background(Color::transparent())
            .on_tapped(move || tap(index));
        let select = on_select.clone();
        let button = RadioButton::new("")
            .automation_name(title)
            .help_text(help)
            .group(id)
            .checked(selected == Some(index))
            // Keep the native focus rectangle inside the space reserved for the glyph.
            .min_width(0.0)
            .width(28.0)
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Center)
            .on_checked(move || select(index));
        rows.push(grid((hit_area, button)).into());
    }
    let rows = vstack(rows).spacing(0.0);
    border(scroll_viewer(rows).automation_id(id).max_height(300.0))
        .padding(Thickness::xy(12.0, 2.0))
        .corner_radius(8.0)
        .background(ThemeRef::CardBackground)
        .border_brush(ThemeRef::CardStroke)
        .border_thickness(Thickness::uniform(1.0))
        .into()
}
