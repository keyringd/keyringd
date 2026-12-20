use gtk4::glib::object::Cast;
use gtk4::prelude::{AccessibleExtManual, CheckButtonExt};
use gtk4::prelude::{BoxExt, WidgetExt};
use libadwaita::prelude::{ActionRowExt, PreferencesGroupExt};

use keyringd_ui_core::text as ui_text;

use crate::app::ui::page_header::PageHeaderView;
use crate::app::ui::radio_button::RadioButtonView;

pub(in crate::app::ui) struct ProfileFormPage {
    pub(super) name_group: libadwaita::PreferencesGroup,
    pub(super) passkey_group: libadwaita::PreferencesGroup,
    pub(super) preparation: libadwaita::PreferencesGroup,
    pub(super) method: libadwaita::PreferencesGroup,
    pub(super) fido: RadioButtonView,
    pub(super) piv: RadioButtonView,
    pub(super) location: libadwaita::PreferencesGroup,
    pub(super) phone: RadioButtonView,
    pub(super) usb: RadioButtonView,
    pub(super) auth: gtk4::Switch,
    pub(super) auth_group: libadwaita::PreferencesGroup,
    pub(in crate::app::ui) root: gtk4::Widget,
    pub(in crate::app::ui) name: libadwaita::EntryRow,
    pub(in crate::app::ui) create_passkey: RadioButtonView,
    pub(in crate::app::ui) existing_passkey: RadioButtonView,
    pub(in crate::app::ui) advanced: gtk4::Button,
    pub(in crate::app::ui) status: gtk4::Label,
    pub(in crate::app::ui) cancel: gtk4::Button,
    pub(in crate::app::ui) create: gtk4::Button,
    pub(in crate::app::ui) header: PageHeaderView,
}

impl ProfileFormPage {
    pub(in crate::app::ui) fn render() -> Self {
        let body = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        let name = libadwaita::EntryRow::builder()
            .title(ui_text::PROFILE_SETUP_NAME)
            .build();
        let name_group = libadwaita::PreferencesGroup::new();
        name_group.add(&name);

        let option = |group: &libadwaita::PreferencesGroup, (title, help): (&str, &str)| {
            let radio = RadioButtonView::new(title);
            let row = libadwaita::ActionRow::builder()
                .title(title)
                .subtitle(help)
                .activatable_widget(radio.widget())
                .build();
            row.add_prefix(radio.widget());
            group.add(&row);
            radio
        };
        let passkey_group = libadwaita::PreferencesGroup::new();
        let create_passkey = option(&passkey_group, ui_text::SETUP_CREATE);
        let existing_passkey = option(&passkey_group, ui_text::SETUP_RECOVER);
        existing_passkey
            .widget()
            .set_group(Some(create_passkey.widget()));
        let method = libadwaita::PreferencesGroup::new();
        let fido = option(&method, ui_text::SETUP_USB_PASSKEY);
        let piv = option(&method, ui_text::SETUP_USB_PIV);
        piv.widget().set_group(Some(fido.widget()));
        let location = libadwaita::PreferencesGroup::new();
        let phone = option(&location, ui_text::SETUP_PHONE);
        let usb = option(&location, ui_text::SETUP_USB);
        usb.widget().set_group(Some(phone.widget()));
        let auth = gtk4::Switch::builder().valign(gtk4::Align::Center).build();
        let auth_row = libadwaita::ActionRow::builder()
            .title(ui_text::SETUP_LOCAL_AUTH)
            .subtitle(ui_text::SETUP_AUTH_LINUX)
            .activatable_widget(&auth)
            .build();
        auth_row.add_suffix(&auth);
        let auth_group = libadwaita::PreferencesGroup::new();
        auth_group.add(&auth_row);
        let preparation = libadwaita::PreferencesGroup::new();
        for ((title, description), icon) in ui_text::SETUP_PHONE_INSTRUCTIONS.into_iter().zip([
            "bluetooth-active-symbolic",
            "camera-photo-symbolic",
            "phone-symbolic",
        ]) {
            let row = libadwaita::ActionRow::builder()
                .title(title)
                .subtitle(description)
                .build();
            let image = gtk4::Image::from_icon_name(icon);
            image.add_css_class("accent");
            row.add_prefix(&image);
            preparation.add(&row);
        }
        let advanced = gtk4::Button::with_label(ui_text::PROFILE_SETUP_ADVANCED);
        advanced.set_halign(gtk4::Align::Start);
        let status = gtk4::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .visible(false)
            .build();
        status.add_css_class("error");

        let cancel = gtk4::Button::with_label(ui_text::CANCEL);
        let create = gtk4::Button::with_label(ui_text::PROFILE_SETUP_CREATE);
        create.add_css_class("suggested-action");
        let actions = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        actions.append(&cancel);
        actions.append(&create);
        let action_bar = gtk4::ActionBar::new();
        action_bar.pack_end(&actions);

        body.append(&name_group);
        body.append(&passkey_group);
        body.append(&location);
        body.append(&method);
        body.append(&auth_group);
        body.append(&preparation);
        body.append(&status);
        let header = PageHeaderView::new();
        let wrapper = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        wrapper.append(&header.root);
        wrapper.append(&body);
        let root = libadwaita::ToolbarView::builder()
            .accessible_role(gtk4::AccessibleRole::Group)
            .build();
        root.upcast_ref::<gtk4::Widget>()
            .update_property(&[gtk4::accessible::Property::Label(
                ui_text::PROFILE_SETUP_FORM_ACCESSIBILITY,
            )]);
        let scroll = gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .child(&wrapper)
            .build();
        scroll.set_vexpand(true);
        let main = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        main.append(&scroll);
        main.append(&advanced);
        root.set_content(Some(&main));
        root.add_bottom_bar(&action_bar);
        Self {
            name_group,
            passkey_group,
            preparation,
            method,
            fido,
            piv,
            location,
            phone,
            usb,
            auth,
            auth_group,
            root: root.upcast(),
            name,
            create_passkey,
            existing_passkey,
            advanced,
            status,
            cancel,
            create,
            header,
        }
    }
}
