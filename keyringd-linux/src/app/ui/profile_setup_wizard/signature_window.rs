use crate::app::ui::radio_button::RadioButtonView;
use gtk4::prelude::*;
use keyringd_ui_core::profile_setup_window::{ProfileSetupEvent, SignatureSettings};
use keyringd_ui_core::runtime::UiEventTarget;
use keyringd_ui_core::text;
use libadwaita::prelude::{ActionRowExt, PreferencesGroupExt};

use std::cell::Cell;
use std::rc::Rc;

pub(super) struct SignatureWindow {
    window: libadwaita::Window,
    radios: Vec<RadioButtonView>,
    rendering: Rc<Cell<bool>>,
}

impl SignatureWindow {
    pub(super) fn new(
        parent: &gtk4::Window,
        options: &SignatureSettings,
        target: UiEventTarget<ProfileSetupEvent>,
    ) -> Self {
        let rendering = Rc::new(Cell::new(false));
        let group = libadwaita::PreferencesGroup::builder()
            .title(options.title())
            .description(options.description())
            .margin_start(24)
            .margin_end(24)
            .margin_top(18)
            .margin_bottom(24)
            .build();
        let mut radios = Vec::<RadioButtonView>::new();
        for (index, choice) in options.choices().iter().enumerate() {
            let radio = RadioButtonView::new(choice.label);
            if let Some(first) = radios.first() {
                radio.widget().set_group(Some(first.widget()));
            }
            let events = target.clone();
            let updating = rendering.clone();
            radio.widget().connect_toggled(move |widget| {
                if !updating.get() && widget.is_active() {
                    events.send(ProfileSetupEvent::SignatureChoiceChanged(index));
                }
            });
            let row = libadwaita::ActionRow::builder()
                .title(choice.label)
                .subtitle(choice.description)
                .activatable_widget(radio.widget())
                .build();
            row.add_prefix(radio.widget());
            group.add(&row);
            radios.push(radio);
        }
        let header = libadwaita::HeaderBar::builder()
            .show_start_title_buttons(false)
            .show_end_title_buttons(false)
            .build();
        let cancel = gtk4::Button::with_label(text::CANCEL);
        let apply = gtk4::Button::with_label("Apply");
        apply.add_css_class("suggested-action");
        header.pack_start(&cancel);
        header.pack_end(&apply);
        let view = libadwaita::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&group));
        let window = libadwaita::Window::builder()
            .title(text::PROFILE_SETUP_ADVANCED_TITLE)
            .transient_for(parent)
            .modal(true)
            .destroy_with_parent(true)
            .resizable(false)
            .default_width(480)
            .accessible_role(gtk4::AccessibleRole::Dialog)
            .content(&view)
            .build();
        window.set_default_widget(Some(&apply));
        let events = target.clone();
        cancel.connect_clicked(move |_| events.send(ProfileSetupEvent::SignatureSettingsCancelled));
        let events = target.clone();
        apply.connect_clicked(move |_| events.send(ProfileSetupEvent::SignatureSettingsApplied));
        let events = target.clone();
        window.connect_close_request(move |_| {
            events.send(ProfileSetupEvent::SignatureSettingsCancelled);
            gtk4::glib::Propagation::Stop
        });
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                target.send(ProfileSetupEvent::SignatureSettingsCancelled);
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        window.add_controller(keys);
        Self {
            window,
            radios,
            rendering,
        }
    }

    pub(super) fn render(&self, options: &SignatureSettings) {
        self.rendering.set(true);
        let selected = options.selected();
        for (index, radio) in self.radios.iter().enumerate() {
            radio.widget().set_active(Some(index) == selected);
        }
        self.rendering.set(false);
        if !self.window.is_visible() {
            self.window.present();
        }
    }

    pub(super) fn close(self) {
        self.window.destroy();
    }
}
