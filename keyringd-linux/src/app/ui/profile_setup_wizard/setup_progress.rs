use gtk4::prelude::{AccessibleExtManual, BoxExt, DrawingAreaExtManual, SnapshotExt, WidgetExt};
use keyringd_ui_core::profile_setup_window::{ProfileSetupWindowState, StepStatus};

pub(super) struct SetupProgress {
    markers: [gtk4::Stack; 3],
    labels: [gtk4::Label; 3],
}

impl SetupProgress {
    pub(super) fn new(layout: &gtk4::Box) -> Self {
        static INSTALL_STYLE: std::sync::Once = std::sync::Once::new();
        INSTALL_STYLE.call_once(|| {
            let css = gtk4::CssProvider::new();
            css.load_from_data(".setup-step { border-radius: 999px; border: 1px solid alpha(currentColor, .5); }
                .setup-step.current { background-color: @accent_bg_color; color: @accent_fg_color; border-color: transparent; font-weight: bold; }");
            gtk4::style_context_add_provider_for_display(&gtk4::prelude::WidgetExt::display(layout), &css, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
        });
        let column = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .width_request(220)
            .build();
        let rail = gtk4::Box::builder()
            .orientation(gtk4::Orientation::Vertical)
            .margin_start(26)
            .margin_end(18)
            .margin_top(30)
            .build();
        column.append(&rail);
        layout.append(&column);
        layout.append(
            &gtk4::Separator::builder()
                .orientation(gtk4::Orientation::Vertical)
                .margin_top(18)
                .margin_bottom(18)
                .build(),
        );
        let labels = std::array::from_fn(|_| gtk4::Label::builder().xalign(0.0).build());
        let markers = std::array::from_fn(|i| {
            if i != 0 {
                let line = gtk4::Separator::builder()
                    .orientation(gtk4::Orientation::Vertical)
                    .halign(gtk4::Align::Start)
                    .margin_start(12)
                    .height_request(32)
                    .margin_top(4)
                    .margin_bottom(4)
                    .build();
                rail.append(&line);
            }
            let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
            let marker = gtk4::Stack::builder()
                .width_request(25)
                .height_request(25)
                .accessible_role(gtk4::AccessibleRole::Presentation)
                .build();
            let check = gtk4::Image::from_icon_name("object-select-symbolic");
            check.add_css_class("accent");
            let number = gtk4::DrawingArea::new();
            let digit = (i + 1).to_string();
            number.set_draw_func(move |area, context, width, height| {
                let layout = area.create_pango_layout(Some(&digit));
                // Center the visible digit, excluding the font's ascent and descent margins.
                let (ink, _) = layout.pixel_extents();
                context.translate(
                    (f64::from(width - ink.width()) / 2.0).round() - f64::from(ink.x()),
                    (f64::from(height - ink.height()) / 2.0).round() - f64::from(ink.y()),
                );
                let snapshot = gtk4::Snapshot::new();
                snapshot.append_layout(&layout, &area.color());
                if let Some(node) = snapshot.to_node() {
                    node.draw(context);
                }
            });

            marker.add_named(&number, Some("number"));
            marker.add_named(&check, Some("check"));
            row.append(&marker);
            row.append(&labels[i]);
            rail.append(&row);
            marker
        });
        Self { markers, labels }
    }

    pub(super) fn render(&self, state: &ProfileSetupWindowState) {
        for (i, (title, status)) in state.steps().into_iter().enumerate() {
            let label = &self.labels[i];
            label.set_label(title);
            label.update_property(&[gtk4::accessible::Property::Description(
                status.description(),
            )]);
            let marker = &self.markers[i];
            let number = marker.child_by_name("number").unwrap();
            marker.set_visible_child_name(if status == StepStatus::Completed {
                "check"
            } else {
                "number"
            });
            label.set_css_classes(match status {
                StepStatus::Current => &["heading"],
                StepStatus::Upcoming => &["dim-label"],
                StepStatus::Completed => &[],
            });
            number.set_css_classes(if status == StepStatus::Current {
                &["setup-step", "current"]
            } else {
                &["setup-step", "dim-label"]
            });
        }
    }
}
