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
    pub(super) location: libadwaita::PreferencesGroup,
    pub(super) phone: RadioButtonView,
    pub(super) usb: RadioButtonView,
    pub(super) ca: gtk4::Expander,
    pub(super) p256: RadioButtonView,
    pub(super) p384: RadioButtonView,
    pub(super) auth: gtk4::Switch,
    pub(super) auth_group: libadwaita::PreferencesGroup,
    pub(in crate::app::ui) root: gtk4::Widget,
    pub(in crate::app::ui) name: libadwaita::EntryRow,
    pub(in crate::app::ui) create_passkey: RadioButtonView,
    pub(in crate::app::ui) existing_passkey: RadioButtonView,
    pub(in crate::app::ui) sk_format: RadioButtonView,
    pub(in crate::app::ui) ecdsa_format: RadioButtonView,
    pub(in crate::app::ui) ecdsa_p384_format: RadioButtonView,
    pub(in crate::app::ui) advanced: gtk4::Expander,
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

        let create_passkey = RadioButtonView::new(ui_text::PROFILE_SETUP_CREATE_PASSKEY);

        let create_passkey_row = libadwaita::ActionRow::builder()
            .title(ui_text::PROFILE_SETUP_CREATE_PASSKEY)
            .subtitle(ui_text::PROFILE_SETUP_CREATE_PASSKEY_DESCRIPTION)
            .activatable_widget(create_passkey.widget())
            .build();
        create_passkey_row.add_prefix(create_passkey.widget());

        let existing_passkey = RadioButtonView::new(ui_text::PROFILE_SETUP_EXISTING_PASSKEY);
        existing_passkey
            .widget()
            .set_group(Some(create_passkey.widget()));
        let existing_passkey_row = libadwaita::ActionRow::builder()
            .title(ui_text::PROFILE_SETUP_EXISTING_PASSKEY)
            .subtitle(ui_text::PROFILE_SETUP_EXISTING_PASSKEY_DESCRIPTION)
            .activatable_widget(existing_passkey.widget())
            .build();
        existing_passkey_row.add_prefix(existing_passkey.widget());

        let passkey_group = libadwaita::PreferencesGroup::builder()
            .title(ui_text::PROFILE_SETUP_PASSKEY)
            .build();
        passkey_group.add(&create_passkey_row);
        passkey_group.add(&existing_passkey_row);

        let option = |group: &libadwaita::PreferencesGroup, title: &str, help: &str| {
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
        let location = libadwaita::PreferencesGroup::new();
        let phone = option(
            &location,
            ui_text::SETUP_PHONE,
            "Scan a QR code to use a passkey.",
        );
        let usb = option(
            &location,
            ui_text::SETUP_USB,
            "Use a connected security key.",
        );
        usb.widget().set_group(Some(phone.widget()));
        let formats = libadwaita::PreferencesGroup::builder()
            .title(ui_text::SETUP_CA)
            .build();
        let p256 = option(
            &formats,
            ui_text::SETUP_CA_DEFAULT,
            ui_text::SETUP_CA_DEFAULT_HELP,
        );
        let p384 = option(
            &formats,
            ui_text::SETUP_CA_P384,
            ui_text::SETUP_CA_P384_HELP,
        );
        p384.widget().set_group(Some(p256.widget()));
        let ca = gtk4::Expander::builder()
            .label(ui_text::PROFILE_SETUP_ADVANCED)
            .child(&formats)
            .build();
        let auth = gtk4::Switch::builder().valign(gtk4::Align::Center).build();
        let auth_row = libadwaita::ActionRow::builder()
            .title(ui_text::SETUP_LOCAL_AUTH)
            .subtitle("Enter a password whenever your TPM key signs.")
            .activatable_widget(&auth)
            .build();
        auth_row.add_suffix(&auth);
        let auth_group = libadwaita::PreferencesGroup::new();
        auth_group.add(&auth_row);
        let sk_format = RadioButtonView::new(ui_text::PROFILE_SETUP_SECURITY_KEY_FORMAT);
        let sk_row = libadwaita::ActionRow::builder()
            .title(ui_text::PROFILE_SETUP_SECURITY_KEY_FORMAT)
            .subtitle(ui_text::PROFILE_SETUP_SECURITY_KEY_DESCRIPTION)
            .activatable_widget(sk_format.widget())
            .build();
        sk_row.add_prefix(sk_format.widget());
        let ecdsa_format = RadioButtonView::new(ui_text::PROFILE_SETUP_ECDSA_FORMAT);
        ecdsa_format.widget().set_group(Some(sk_format.widget()));
        ecdsa_format.widget().set_active(true);
        let ecdsa_row = libadwaita::ActionRow::builder()
            .title(ui_text::PROFILE_SETUP_ECDSA_FORMAT)
            .subtitle(ui_text::PROFILE_SETUP_ECDSA_DESCRIPTION)
            .activatable_widget(ecdsa_format.widget())
            .build();
        ecdsa_row.add_prefix(ecdsa_format.widget());
        let ecdsa_p384_format = RadioButtonView::new(ui_text::PROFILE_SETUP_ECDSA_P384_FORMAT);
        ecdsa_p384_format
            .widget()
            .set_group(Some(sk_format.widget()));
        let ecdsa_p384_row = libadwaita::ActionRow::builder()
            .title(ui_text::PROFILE_SETUP_ECDSA_P384_FORMAT)
            .subtitle(ui_text::PROFILE_SETUP_ECDSA_P384_DESCRIPTION)
            .activatable_widget(ecdsa_p384_format.widget())
            .build();
        ecdsa_p384_row.add_prefix(ecdsa_p384_format.widget());
        let format_group = libadwaita::PreferencesGroup::builder()
            .title(ui_text::PROFILE_SETUP_SIGNATURE_FORMAT)
            .description(ui_text::PROFILE_SETUP_SIGNATURE_DESCRIPTION)
            .build();
        format_group.add(&ecdsa_row);
        format_group.add(&ecdsa_p384_row);
        format_group.add(&sk_row);
        let advanced = gtk4::Expander::builder()
            .label(ui_text::PROFILE_SETUP_ADVANCED)
            .child(&format_group)
            .build();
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
        body.append(&ca);
        body.append(&auth_group);
        body.append(&advanced);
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
        root.set_content(Some(&scroll));
        root.add_bottom_bar(&action_bar);
        Self {
            name_group,
            passkey_group,
            location,
            phone,
            usb,
            ca,
            p256,
            p384,
            auth,
            auth_group,
            root: root.upcast(),
            name,
            create_passkey,
            existing_passkey,
            sk_format,
            ecdsa_format,
            ecdsa_p384_format,
            advanced,
            status,
            cancel,
            create,
            header,
        }
    }
}
