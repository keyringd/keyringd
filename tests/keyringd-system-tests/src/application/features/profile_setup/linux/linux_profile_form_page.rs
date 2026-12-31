use crate::application::features::profile_setup::UsbKeyMethod;
use crate::application::platform::linux::{ELEMENT_TIMEOUT, UiDriver};
use anyhow::Result;
use tokio::runtime::Runtime;

const SUBMIT_LABELS: [&str; 5] = [
    "Next",
    "Show QR Code",
    "Try again",
    "Create Device Key",
    "Create PIV Key",
];

pub struct LinuxProfileFormPage<'a> {
    pub(crate) runtime: &'a Runtime,
    pub(crate) session: UiDriver,
}

impl super::super::ProfileFormPageDriver for LinuxProfileFormPage<'_> {
    fn enter_profile_name(&self, name: &str) -> Result<()> {
        self.runtime.block_on(async {
            let field = self
                .session
                .wait_for_text_entry("Profile name", ELEMENT_TIMEOUT)
                .await?;
            self.session.replace_text(&field, name).await
        })
    }

    fn content(&mut self) -> Result<super::super::ProfileSetupForm> {
        self.runtime.block_on(async {
            let create = self
                .session
                .wait_for_any_visible_action(&SUBMIT_LABELS, ELEMENT_TIMEOUT)
                .await?;
            let (create_label, create_enabled) = self.session.action_status(&create).await?;
            Ok(super::super::ProfileSetupForm {
                create_enabled,
                create_label,
                messages: self
                    .session
                    .visible_names_with_role(atspi::Role::Label)
                    .await?,
            })
        })
    }

    fn show_ca_settings(&self) -> Result<()> {
        self.open_settings("CA signature format")
    }

    fn show_advanced_settings(&self) -> Result<()> {
        self.open_settings("SSH authentication signature format")
    }

    fn capture_settings(&self, name: &str) -> Result<()> {
        keyringd_testkit::record_image(name, self.runtime.block_on(self.session.capture())?)
    }
    fn close_settings(&self, apply: bool) -> Result<()> {
        self.runtime.block_on(async {
            let dialog = self.settings().await?;
            let action = dialog
                .wait_for_enabled_action(if apply { "Apply" } else { "Cancel" }, ELEMENT_TIMEOUT)
                .await?;
            dialog.click(&action).await?;
            self.session
                .application()
                .wait_for_visible_absence("Apply", ELEMENT_TIMEOUT)
                .await
        })
    }
    fn select_p384_ca_format(&self) -> Result<()> {
        self.runtime.block_on(
            self.session
                .application()
                .select_radio_button("Passkey · P-384", ELEMENT_TIMEOUT),
        )
    }
    fn select_p384_piv_ca_format(&self) -> Result<()> {
        self.runtime.block_on(
            self.session
                .application()
                .select_radio_button("PIV · P-384", ELEMENT_TIMEOUT),
        )
    }

    fn select_p384_signature_format(&self) -> Result<()> {
        self.runtime.block_on(
            self.session
                .application()
                .select_radio_button("ecdsa-sha2-nistp384", ELEMENT_TIMEOUT),
        )
    }

    fn select_new_roaming_key(&self) -> Result<()> {
        self.runtime.block_on(
            self.session
                .select_radio_button("Create a new key", ELEMENT_TIMEOUT),
        )
    }

    fn select_existing_roaming_key(&self) -> Result<()> {
        self.runtime.block_on(
            self.session
                .select_radio_button("Use an existing key", ELEMENT_TIMEOUT),
        )
    }

    fn select_usb_method(&self, method: UsbKeyMethod) -> Result<()> {
        self.runtime.block_on(self.session.select_radio_button(
            if method == UsbKeyMethod::Piv {
                "YubiKey PIV"
            } else {
                "Passkey"
            },
            ELEMENT_TIMEOUT,
        ))
    }
    fn select_location(&self, phone: bool) -> Result<()> {
        self.runtime.block_on(self.session.select_radio_button(
            if phone {
                "Phone or tablet"
            } else {
                "USB security key"
            },
            ELEMENT_TIMEOUT,
        ))
    }
    fn submit(&mut self) -> Result<()> {
        self.runtime.block_on(async {
            let create = self
                .session
                .wait_for_any_visible_action(&SUBMIT_LABELS, ELEMENT_TIMEOUT)
                .await?;
            self.session.click(&create).await
        })
    }
}

impl LinuxProfileFormPage<'_> {
    async fn settings(&self) -> Result<UiDriver> {
        let app = self.session.application();
        let (dialog, _) = app.wait_for_dialog_action("Apply", ELEMENT_TIMEOUT).await?;
        Ok(app.within(&dialog))
    }
    fn open_settings(&self, title: &str) -> Result<()> {
        self.runtime.block_on(async {
            let action = self
                .session
                .wait_for_enabled_action("Signature format…", ELEMENT_TIMEOUT)
                .await?;
            self.session.click(&action).await?;
            self.settings()
                .await?
                .wait_for_visible_name(title, ELEMENT_TIMEOUT)
                .await?;
            Ok(())
        })
    }
}
