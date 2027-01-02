use super::{SignatureSettings, StepStatus};
use super::{UsbKeyMethod, WizardPage, WizardSettings};
use crate::text;
use keyringd_core::application::ProfileSetupFailure;
use keyringd_core::application::{DeviceKeySetupConfig, RoamingKeyLocation};
use keyringd_core::application::{ProfileSetupProgress, RoamingKeyChoice};
use keyringd_core::application::{ProfileSetupRequest, RoamingKeySetup};
use keyringd_core::model::Profile;
use keyringd_core::model::device_key::LocalAuthentication;
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;

use super::{
    EditingPage, HybridPrompt, PasskeyNotFoundChoice, ProfileSetupEvent,
    ProfileSetupInteractionPresentation, ProfileSetupNotice, ProfileSetupPrompt,
    ProfileSetupScreen, ProfileSetupWindowCommand, ProfileSetupWindowEvent, RoamingKeySelection,
};
use crate::ComponentModel;
use crate::key_operation::AuthenticatorPromptKind;
use crate::key_operation::AuthenticatorPromptPurpose;
use crate::key_operation::KeyOperationCommand;
use crate::pin_prompt_window::PinPromptCommand;
use crate::security_key_window::AuthenticatorPromptStage;
#[cfg(test)]
use keyringd_core::application::ApplicationError;
use keyringd_fido::AuthenticatorTransport;

/// Owns the setup window's form, running interaction, and completion state.
#[derive(Clone)]
pub enum ProfileSetupWindowState {
    Editing {
        wizard: WizardSettings,
        display_name: String,
        roaming_key: RoamingKeyChoice,
        signature_algorithm: SshSignatureAlgorithm,
        notice: Option<ProfileSetupNotice>,
        page: EditingPage,
    },
    Running {
        wizard: WizardSettings,
        display_name: String,
        roaming_key: RoamingKeyChoice,
        signature_algorithm: SshSignatureAlgorithm,
        progress: ProfileSetupProgress,
        prompt: ProfileSetupPrompt,
    },
    Completed {
        profile: Box<Profile>,
        window_error: Option<String>,
    },
}

impl PartialEq for ProfileSetupWindowState {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Editing {
                    wizard: a_wizard,
                    display_name: a_display_name,
                    roaming_key: a_roaming_key,
                    signature_algorithm: a_signature_algorithm,
                    notice: a_notice,
                    page: a_page,
                },
                Self::Editing {
                    wizard: b_wizard,
                    display_name: b_display_name,
                    roaming_key: b_roaming_key,
                    signature_algorithm: b_signature_algorithm,
                    notice: b_notice,
                    page: b_page,
                },
            ) => {
                a_wizard == b_wizard
                    && a_display_name == b_display_name
                    && a_roaming_key == b_roaming_key
                    && a_signature_algorithm == b_signature_algorithm
                    && a_notice == b_notice
                    && a_page == b_page
            }
            (
                Self::Running {
                    wizard: a_wizard,
                    display_name: a_display_name,
                    roaming_key: a_roaming_key,
                    signature_algorithm: a_signature_algorithm,
                    progress: a_progress,
                    prompt: a_prompt,
                },
                Self::Running {
                    wizard: b_wizard,
                    display_name: b_display_name,
                    roaming_key: b_roaming_key,
                    signature_algorithm: b_signature_algorithm,
                    progress: b_progress,
                    prompt: b_prompt,
                },
            ) => {
                a_wizard == b_wizard
                    && a_display_name == b_display_name
                    && a_roaming_key == b_roaming_key
                    && a_signature_algorithm == b_signature_algorithm
                    && a_progress == b_progress
                    && a_prompt == b_prompt
            }
            // A completed setup is an immutable snapshot of this newly created profile.
            (
                Self::Completed {
                    profile: a,
                    window_error: a_error,
                },
                Self::Completed {
                    profile: b,
                    window_error: b_error,
                },
            ) => a.id() == b.id() && a_error == b_error,
            _ => false,
        }
    }
}

impl ProfileSetupWindowState {
    #[cfg(test)]
    pub(crate) fn source_form() -> Self {
        let mut state = Self::editing();
        if let Self::Editing { wizard, .. } = &mut state {
            wizard.page = WizardPage::UsbMethod;
            wizard.intent_selected = true;
            wizard.location = RoamingKeyLocation::SecurityKey;
        }
        state
    }

    fn wizard(&self) -> Option<&WizardSettings> {
        match self {
            Self::Editing { wizard, .. } | Self::Running { wizard, .. } => Some(wizard),
            Self::Completed { .. } => None,
        }
    }
    pub fn page(&self) -> WizardPage {
        self.wizard().map_or(WizardPage::Done, |wizard| wizard.page)
    }
    pub fn intent_selected(&self) -> bool {
        self.wizard().is_some_and(|wizard| wizard.intent_selected)
    }
    pub fn location(&self) -> RoamingKeyLocation {
        self.wizard()
            .map(|wizard| wizard.location)
            .unwrap_or_default()
    }
    pub fn signature_draft(&self) -> Option<&SignatureSettings> {
        self.wizard()?.signature_draft.as_ref()
    }

    pub fn can_edit_signature(&self) -> bool {
        self.screen() == ProfileSetupScreen::Form
            && ((self.show_ca()
                && matches!(
                    self.page(),
                    WizardPage::UsbMethod | WizardPage::PhonePreparation
                ))
                || self.configuring_device())
    }

    fn signature_settings(&self) -> Option<SignatureSettings> {
        if !self.can_edit_signature() {
            return None;
        }
        let wizard = self.wizard()?;
        Some(if self.configuring_device() {
            SignatureSettings::Device(self.signature_algorithm())
        } else if self.using_piv() {
            SignatureSettings::Piv(wizard.piv_algorithm)
        } else {
            SignatureSettings::Passkey(wizard.passkey_signature_algorithm.clone())
        })
    }

    pub fn using_piv(&self) -> bool {
        self.usb_method() == UsbKeyMethod::Piv
    }
    pub(super) fn usb_method(&self) -> UsbKeyMethod {
        self.wizard()
            .filter(|wizard| wizard.location == RoamingKeyLocation::SecurityKey)
            .map_or(UsbKeyMethod::Passkey, |wizard| wizard.usb_method)
    }
    pub fn local_auth(&self) -> bool {
        self.wizard().is_some_and(|wizard| wizard.local_auth)
    }
    pub fn configuring_device(&self) -> bool {
        self.page() == WizardPage::Device && self.accepts_interaction()
    }
    pub fn show_ca(&self) -> bool {
        matches!(
            self.page(),
            WizardPage::PhonePreparation | WizardPage::UsbMethod | WizardPage::Source
        ) && self.roaming_key() == RoamingKeyChoice::CreateNew
    }
    pub fn heading(&self) -> &'static str {
        match self.page() {
            WizardPage::Name => "Create your Profile",
            WizardPage::PhonePreparation => "Create a Passkey",
            WizardPage::Source if self.is_running() => "Roaming Key",
            WizardPage::Intent | WizardPage::Source | WizardPage::UsbMethod => {
                "Set up your Roaming Key"
            }
            WizardPage::Device => "Set up your Device Key",
            WizardPage::Approval => text::SECURITY_KEY_AUTHORIZE_HEADING,
            WizardPage::Done => "Profile created",
        }
    }
    pub fn question(&self) -> Option<&'static str> {
        match self.page() {
            WizardPage::Intent => Some("Do you want to create a new key or use an existing one?"),
            WizardPage::Source if self.show_ca() => {
                Some("Where do you want to create your Roaming Key?")
            }
            WizardPage::Source => Some("Where is your Roaming Key?"),
            WizardPage::UsbMethod if !self.show_ca() => Some("Which type of key did you use?"),
            WizardPage::UsbMethod => Some("How do you want to use your security key?"),
            _ => None,
        }
    }
    pub fn guidance(&self) -> &'static str {
        match self.page() {
            WizardPage::Name => {
                "Give this SSH identity a name. Have your phone or USB security key ready. You’ll also create a Device Key for everyday use on this computer."
            }
            WizardPage::Intent => "Use one Roaming Key to approve each computer you use for SSH.",
            WizardPage::PhonePreparation => {
                "Get your phone or tablet ready to create your Roaming Key."
            }
            WizardPage::UsbMethod if !self.show_ca() => {
                "Your existing key keeps its original signature format."
            }
            WizardPage::UsbMethod if self.using_piv() => text::PROFILE_SETUP_PIV_GUIDANCE,
            WizardPage::UsbMethod => "Choose a key type that your SSH servers support.",
            WizardPage::Source if self.show_ca() => {
                "You’ll need this device again to approve this computer. The new key stays on it even if you close setup."
            }
            WizardPage::Source => "Your existing key keeps its original signature format.",
            WizardPage::Device => {
                "Keep your Roaming Key ready to approve this computer. You can’t go back after creating the Device Key."
            }
            _ => "",
        }
    }
    pub fn steps(&self) -> [(&'static str, StepStatus); 3] {
        let current = match self.page() {
            WizardPage::Name => 0,
            WizardPage::Intent
            | WizardPage::Source
            | WizardPage::UsbMethod
            | WizardPage::PhonePreparation => 1,
            WizardPage::Device | WizardPage::Approval => 2,
            WizardPage::Done => 3,
        };
        std::array::from_fn(|i| {
            let status = match i.cmp(&current) {
                std::cmp::Ordering::Less => StepStatus::Completed,
                std::cmp::Ordering::Equal => StepStatus::Current,
                std::cmp::Ordering::Greater => StepStatus::Upcoming,
            };
            (["Name", "Roaming Key", "Device Key"][i], status)
        })
    }
    pub fn name(&self) -> &str {
        match self {
            Self::Editing { display_name, .. } | Self::Running { display_name, .. } => display_name,
            Self::Completed { profile, .. } => profile.display_name(),
        }
    }

    pub fn is_editing(&self) -> bool {
        matches!(self, Self::Editing { .. })
    }

    pub fn editing() -> Self {
        Self::Editing {
            wizard: WizardSettings::default(),
            display_name: String::new(),
            roaming_key: RoamingKeyChoice::CreateNew,
            signature_algorithm: SshSignatureAlgorithm::EcdsaSha2NistP256,
            notice: None,
            page: EditingPage::Form,
        }
    }

    pub fn signature_algorithm(&self) -> SshSignatureAlgorithm {
        match self {
            Self::Editing {
                signature_algorithm,
                ..
            }
            | Self::Running {
                signature_algorithm,
                ..
            } => signature_algorithm.clone(),
            Self::Completed { profile, .. } => profile.device_key().signature_algorithm(),
        }
    }
    pub fn progress(&self) -> Option<ProfileSetupProgress> {
        match self {
            Self::Running { progress, .. } => Some(*progress),
            Self::Editing { .. } | Self::Completed { .. } => None,
        }
    }

    fn prompt_purpose(
        progress: ProfileSetupProgress,
        roaming_key: RoamingKeyChoice,
        method: UsbKeyMethod,
    ) -> Option<AuthenticatorPromptPurpose> {
        if method == UsbKeyMethod::Piv {
            return match progress {
                ProfileSetupProgress::Starting if roaming_key == RoamingKeyChoice::CreateNew => {
                    Some(AuthenticatorPromptPurpose::CreatePiv)
                }
                ProfileSetupProgress::WaitingForPiv { .. } => {
                    Some(AuthenticatorPromptPurpose::CreatePiv)
                }
                ProfileSetupProgress::ProvisioningDeviceKey => {
                    Some(AuthenticatorPromptPurpose::ApproveWithPiv)
                }
                _ => None,
            };
        }
        match (roaming_key, progress) {
            (RoamingKeyChoice::CreateNew, ProfileSetupProgress::CreatingPasskey) => {
                Some(AuthenticatorPromptPurpose::CreatePasskey)
            }
            (RoamingKeyChoice::CreateNew, ProfileSetupProgress::ProvisioningDeviceKey) => {
                Some(AuthenticatorPromptPurpose::AuthorizeWithNewPasskey)
            }
            (RoamingKeyChoice::Existing, ProfileSetupProgress::DiscoveringPasskey) => {
                Some(AuthenticatorPromptPurpose::FindExistingPasskey)
            }
            (RoamingKeyChoice::Existing, ProfileSetupProgress::RecoveringPasskeyPublicKey) => {
                Some(AuthenticatorPromptPurpose::RecoverPasskeyPublicKey)
            }
            (RoamingKeyChoice::Existing, ProfileSetupProgress::ProvisioningDeviceKey) => {
                Some(AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey)
            }
            _ => None,
        }
    }

    pub fn operation_purpose(&self) -> Option<AuthenticatorPromptPurpose> {
        match self {
            Self::Running {
                progress,
                roaming_key,
                ..
            } => Self::prompt_purpose(*progress, *roaming_key, self.usb_method()),
            Self::Editing { .. } | Self::Completed { .. } => None,
        }
    }

    pub fn notice(&self) -> Option<&ProfileSetupNotice> {
        match self {
            Self::Editing { notice, .. } => notice.as_ref(),
            Self::Running { .. } | Self::Completed { .. } => None,
        }
    }

    pub fn editing_page(&self) -> Option<EditingPage> {
        match self {
            Self::Editing { page, .. } => Some(*page),
            _ => None,
        }
    }

    pub fn screen(&self) -> ProfileSetupScreen {
        if matches!(
            self,
            Self::Running {
                prompt: ProfileSetupPrompt::Cancelling { .. },
                ..
            }
        ) {
            ProfileSetupScreen::Cancelling
        } else if self.completed_profile().is_some() {
            ProfileSetupScreen::Completed
        } else if self.roaming_key_selection().is_some() {
            ProfileSetupScreen::RoamingKeySelection
        } else if matches!(self.editing_page(), Some(EditingPage::PasskeyNotFound(_))) {
            ProfileSetupScreen::PasskeyNotFound
        } else if self.is_running() && !self.configuring_device() {
            ProfileSetupScreen::Interaction
        } else {
            ProfileSetupScreen::Form
        }
    }

    pub fn can_start(&self) -> bool {
        if self.configuring_device() {
            return true;
        }
        self.is_editing()
            && !self.name().trim().is_empty()
            && match self.page() {
                WizardPage::Name
                | WizardPage::Source
                | WizardPage::UsbMethod
                | WizardPage::PhonePreparation => true,
                WizardPage::Intent => self.intent_selected(),
                _ => false,
            }
    }

    pub fn submit_label(&self) -> &'static str {
        if self.configuring_device() {
            "Create Device Key"
        } else if matches!(self.notice(), Some(ProfileSetupNotice::OperationFailed(_)))
            && matches!(
                self.page(),
                WizardPage::Source | WizardPage::UsbMethod | WizardPage::PhonePreparation
            )
        {
            text::PROFILE_SETUP_RETRY
        } else if self.page() == WizardPage::UsbMethod && self.using_piv() && self.show_ca() {
            text::PROFILE_SETUP_CREATE_PIV
        } else if self.page() == WizardPage::PhonePreparation {
            "Show QR Code"
        } else {
            "Next"
        }
    }

    pub fn can_go_back(&self) -> bool {
        if self.using_piv()
            && matches!(
                self.prompt(),
                ProfileSetupPrompt::Authenticator {
                    stage: AuthenticatorPromptStage::UserPresenceAfterPin,
                    ..
                }
            )
        {
            return false;
        }
        !matches!(
            self.page(),
            WizardPage::Name | WizardPage::Device | WizardPage::Approval | WizardPage::Done
        ) && self.screen() != ProfileSetupScreen::Cancelling
    }

    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }

    pub fn roaming_key(&self) -> RoamingKeyChoice {
        match self {
            Self::Editing { roaming_key, .. } | Self::Running { roaming_key, .. } => *roaming_key,
            Self::Completed { .. } => RoamingKeyChoice::CreateNew,
        }
    }

    pub fn prompt(&self) -> &ProfileSetupPrompt {
        match self {
            Self::Running { prompt, .. } => prompt,
            Self::Editing { .. } | Self::Completed { .. } => &ProfileSetupPrompt::Hidden,
        }
    }

    pub fn selection_heading(&self) -> &'static str {
        if self.using_piv() {
            text::PROFILE_SETUP_CHOOSE_PIV
        } else {
            text::PROFILE_SETUP_CHOOSE_PASSKEY
        }
    }

    pub fn selection_description(&self) -> &'static str {
        if self.using_piv() {
            text::PROFILE_SETUP_CHOOSE_PIV_DESCRIPTION
        } else {
            text::PROFILE_SETUP_CHOOSE_PASSKEY_DESCRIPTION
        }
    }

    pub fn roaming_key_selection(&self) -> Option<&RoamingKeySelection> {
        match self {
            Self::Running {
                prompt: ProfileSetupPrompt::RoamingKeySelection(selection),
                ..
            } => Some(selection),
            _ => None,
        }
    }

    pub fn completed_profile(&self) -> Option<&Profile> {
        match self {
            Self::Completed { profile, .. } => Some(profile),
            Self::Editing { .. } | Self::Running { .. } => None,
        }
    }

    pub fn progress_message(&self) -> Option<&'static str> {
        self.progress()
            .map(crate::profile_setup_window::progress_message)
    }

    pub fn interaction_presentation(&self) -> ProfileSetupInteractionPresentation {
        use ProfileSetupInteractionPresentation as Presentation;
        if self.configuring_device() {
            return Presentation::Hidden;
        }
        let Self::Running {
            prompt, progress, ..
        } = self
        else {
            return Presentation::Hidden;
        };
        let purpose = self.operation_purpose();
        let status = crate::profile_setup_window::progress_message(*progress);
        let authenticator_prompt = |transport, stage| Presentation::AuthenticatorPrompt {
            transport,
            stage,
            purpose: purpose.clone(),
            status,
        };
        match prompt {
            ProfileSetupPrompt::Hidden => Presentation::Preparing { status },
            ProfileSetupPrompt::RoamingKeySelection(_) => Presentation::Hidden,
            ProfileSetupPrompt::Cancelling { .. } => Presentation::Cancelling,
            ProfileSetupPrompt::Pin {
                request_id,
                request,
            } => Presentation::SecurityKeyPin {
                request_id: *request_id,
                request: request.clone(),
                purpose: purpose.clone(),
                status,
            },
            ProfileSetupPrompt::Preparing => match *progress {
                ProfileSetupProgress::WaitingForPiv { reason } => {
                    Presentation::WaitingForPiv { reason, status }
                }
                _ => Presentation::WaitingForAuthenticator { purpose, status },
            },
            ProfileSetupPrompt::Hybrid(prompt) => Presentation::HybridQr(prompt.clone()),
            ProfileSetupPrompt::SecurityKeyActivationPending { .. } => authenticator_prompt(
                AuthenticatorTransport::usb(),
                AuthenticatorPromptStage::Waiting,
            ),
            ProfileSetupPrompt::Authenticator { transport, stage } => {
                authenticator_prompt(transport.clone(), *stage)
            }
        }
    }

    pub fn notice_message(&self) -> Option<&str> {
        match self {
            Self::Editing { notice, .. } => notice.as_ref().map(ProfileSetupNotice::message),
            Self::Completed { window_error, .. } => window_error.as_deref(),
            _ => None,
        }
    }
}

impl Default for ProfileSetupWindowState {
    fn default() -> Self {
        Self::editing()
    }
}

impl ComponentModel for ProfileSetupWindowState {
    type Event = ProfileSetupWindowEvent;
    type Command = ProfileSetupWindowCommand;

    fn update(&mut self, event: Self::Event) -> Option<Self::Command> {
        use ProfileSetupWindowEvent as Event;
        match event {
            Event::Input(event) => self.input(event),
            Event::KeyOperation(command) => self.key_operation(command),
            Event::Finished(result) => self.finish(result),
            Event::TrustEntriesOpened(result) => {
                if let Self::Completed { window_error, .. } = self {
                    *window_error = result.err();
                }
                None
            }
            Event::DeviceConfigurationRequested => {
                if self.accepts_interaction()
                    && let Self::Running { wizard, prompt, .. } = self
                    && wizard.page == WizardPage::Source
                {
                    wizard.page = WizardPage::Device;
                    *prompt = ProfileSetupPrompt::Hidden;
                }
                None
            }
            Event::Progressed(progress) => {
                if self.accepts_interaction()
                    && let Self::Running {
                        progress: current,
                        prompt,
                        ..
                    } = self
                {
                    *current = progress;
                    *prompt = ProfileSetupPrompt::Preparing;
                }
                None
            }
            Event::RoamingKeySelectionRequested(labels) => {
                if self.accepts_interaction()
                    && let Self::Running { prompt, wizard, .. } = self
                    && wizard.page == WizardPage::Source
                    && !labels.is_empty()
                {
                    *prompt =
                        ProfileSetupPrompt::RoamingKeySelection(RoamingKeySelection::new(labels));
                }
                None
            }
            Event::SecurityKeyActivationRejected => {
                if let Self::Running { prompt, .. } = self
                    && let ProfileSetupPrompt::SecurityKeyActivationPending { fallback } = prompt
                {
                    *prompt = ProfileSetupPrompt::Hybrid(fallback.clone());
                }
                None
            }
            Event::PinRequested {
                request_id,
                prompt: request,
            } => {
                if self.accepts_interaction()
                    && let Self::Running {
                        prompt, progress, ..
                    } = self
                {
                    if matches!(progress, ProfileSetupProgress::WaitingForPiv { .. }) {
                        *progress = ProfileSetupProgress::Starting;
                    }
                    *prompt = ProfileSetupPrompt::Pin {
                        request_id,
                        request,
                    };
                }
                None
            }
        }
    }
}

impl ProfileSetupWindowState {
    fn accepts_interaction(&self) -> bool {
        matches!(self, Self::Running { prompt, .. }
            if !matches!(prompt, ProfileSetupPrompt::Cancelling { .. }))
    }

    pub fn is_closing(&self) -> bool {
        matches!(
            self,
            Self::Running {
                prompt: ProfileSetupPrompt::Cancelling { close_window: true },
                ..
            }
        )
    }

    pub fn pin_request_id(&self) -> Option<crate::key_operation::KeyInteractionId> {
        match self {
            Self::Running {
                prompt: ProfileSetupPrompt::Pin { request_id, .. },
                ..
            } => Some(*request_id),
            _ => None,
        }
    }

    pub fn cancelled(&self) -> bool {
        matches!(self.notice(), Some(ProfileSetupNotice::Cancelled))
    }

    pub fn error(&self) -> Option<&str> {
        self.notice()
            .filter(|notice| notice.is_error())
            .map(ProfileSetupNotice::message)
    }

    pub fn completed_id(&self) -> Option<&keyringd_core::model::ProfileId> {
        self.completed_profile().map(Profile::id)
    }

    fn input(&mut self, event: ProfileSetupEvent) -> Option<ProfileSetupWindowCommand> {
        use ProfileSetupEvent as Event;
        use ProfileSetupWindowCommand as Command;
        if matches!(
            self,
            Self::Running {
                prompt: ProfileSetupPrompt::Cancelling { .. },
                ..
            }
        ) {
            return None;
        }
        // While a sheet is open, only its actions can change the form.
        if let Self::Editing {
            wizard,
            signature_algorithm,
            ..
        }
        | Self::Running {
            wizard,
            signature_algorithm,
            ..
        } = self
            && !matches!(event, Event::Dismissed)
            && let Some(draft) = &mut wizard.signature_draft
        {
            match event {
                Event::SignatureChoiceChanged(index) => draft.select(index),
                Event::SignatureSettingsApplied => {
                    if let Some(choice) = wizard.signature_draft.take() {
                        choice.apply(wizard, signature_algorithm);
                    }
                }
                Event::SignatureSettingsCancelled => wizard.signature_draft = None,
                _ => {}
            }
            return None;
        }
        match event {
            Event::SignatureSettingsRequested => {
                if let Some(settings) = self.signature_settings()
                    && let Self::Editing { wizard, .. } | Self::Running { wizard, .. } = self
                {
                    wizard.signature_draft = Some(settings);
                }
            }
            Event::SignatureChoiceChanged(_)
            | Event::SignatureSettingsApplied
            | Event::SignatureSettingsCancelled => {}
            Event::NameChanged(name) => {
                if let Self::Editing {
                    display_name,
                    notice,
                    ..
                } = self
                    && *display_name != name
                {
                    *display_name = name;
                    if !matches!(
                        notice,
                        Some(ProfileSetupNotice::NewPasskeyAfterFailedRecovery)
                    ) {
                        *notice = None;
                    }
                }
            }
            Event::UsbMethodSelected(method) => {
                if let Self::Editing { wizard, notice, .. } = self
                    && wizard.page == WizardPage::UsbMethod
                    && wizard.usb_method != method
                {
                    wizard.usb_method = method;
                    *notice = None;
                }
            }
            Event::LocationChanged(location) => {
                if let Self::Editing { wizard, notice, .. } = self
                    && matches!(wizard.page, WizardPage::Source | WizardPage::UsbMethod)
                    && wizard.location != location
                {
                    wizard.location = location;
                    wizard.usb_method = UsbKeyMethod::Passkey;
                    wizard.page = WizardPage::Source;
                    *notice = None;
                }
            }
            Event::LocalAuthenticationToggled => {
                if self.configuring_device()
                    && let Self::Running { wizard, .. } = self
                {
                    wizard.local_auth = !wizard.local_auth;
                }
            }
            Event::RoamingKeyChanged(choice) => {
                if let Self::Editing { wizard, .. } = self {
                    wizard.intent_selected = true;
                }
                if let Self::Editing {
                    roaming_key,
                    notice,
                    ..
                } = self
                    && *roaming_key != choice
                {
                    *roaming_key = choice;
                    if choice == RoamingKeyChoice::Existing
                        || !matches!(
                            notice,
                            Some(ProfileSetupNotice::NewPasskeyAfterFailedRecovery)
                        )
                    {
                        *notice = None;
                    }
                }
            }
            Event::SetupRequested
            | Event::RoamingKeySelectionConfirmed
            | Event::PasskeyNotFoundChoiceConfirmed => return self.primary(),
            Event::PasskeyNotFoundChoiceChanged(choice) => {
                if let Self::Editing { page, .. } = self
                    && matches!(page, EditingPage::PasskeyNotFound(_))
                {
                    *page = EditingPage::PasskeyNotFound(choice);
                }
            }
            Event::BackToSetup | Event::BackRequested if !self.can_go_back() => return None,
            Event::BackToSetup | Event::BackRequested => match self {
                Self::Running { prompt, .. } => {
                    *prompt = ProfileSetupPrompt::Cancelling {
                        close_window: false,
                    };
                    return Some(Command::CancelOperation);
                }
                Self::Editing {
                    page,
                    notice,
                    wizard,
                    ..
                } => {
                    if *page == EditingPage::Form {
                        wizard.page = if matches!(
                            wizard.page,
                            WizardPage::UsbMethod | WizardPage::PhonePreparation
                        ) {
                            wizard.usb_method = UsbKeyMethod::Passkey;
                            WizardPage::Source
                        } else if wizard.page == WizardPage::Source {
                            WizardPage::Intent
                        } else {
                            WizardPage::Name
                        };
                    }
                    *page = EditingPage::Form;
                    *notice = None;
                }
                Self::Completed { .. } => {}
            },
            Event::Dismissed => {
                if let Self::Editing { wizard, .. } | Self::Running { wizard, .. } = self {
                    wizard.signature_draft = None;
                }
                if let Self::Running { prompt, .. } = self {
                    *prompt = ProfileSetupPrompt::Cancelling { close_window: true };
                    return Some(Command::CancelOperation);
                }
                return Some(Command::CloseWindow);
            }
            Event::ShowTrustEntries => {
                return self.completed_id().cloned().map(Command::OpenTrustEntries);
            }
            Event::RoamingKeyChoiceChanged(index) => {
                if let Self::Running {
                    prompt: ProfileSetupPrompt::RoamingKeySelection(selection),
                    ..
                } = self
                {
                    selection.select(index);
                }
            }
            Event::PinCompleted {
                request_id,
                command,
            } => {
                if self.pin_request_id() != Some(request_id) {
                    return None;
                }
                if let Self::Running { prompt, .. } = self {
                    *prompt = if matches!(command, PinPromptCommand::Submit(_)) {
                        ProfileSetupPrompt::Authenticator {
                            transport: AuthenticatorTransport::usb(),
                            stage: AuthenticatorPromptStage::UserPresenceAfterPin,
                        }
                    } else {
                        ProfileSetupPrompt::Preparing
                    };
                }
                return Some(Command::RespondPin {
                    request_id,
                    command,
                });
            }
            Event::UseSecurityKeyRequested(operation_id) => {
                let Self::Running { prompt, .. } = self else {
                    return None;
                };
                let ProfileSetupPrompt::Hybrid(qr) = prompt else {
                    return None;
                };
                if qr.operation_id != operation_id
                    || !qr.security_key_available
                    || !qr.context.allows_security_key_choice()
                {
                    return None;
                }
                let fallback = qr.clone();
                *prompt = ProfileSetupPrompt::SecurityKeyActivationPending { fallback };
                return Some(Command::UseUsb(operation_id));
            }
        }
        None
    }

    fn primary(&mut self) -> Option<ProfileSetupWindowCommand> {
        use ProfileSetupWindowCommand as Command;
        match self {
            Self::Running {
                prompt,
                wizard,
                signature_algorithm,
                ..
            } => {
                if wizard.page == WizardPage::Device {
                    wizard.page = WizardPage::Approval;
                    *prompt = ProfileSetupPrompt::Preparing;
                    return Some(Command::ConfigureDeviceKey(DeviceKeySetupConfig {
                        signature_algorithm: signature_algorithm.clone(),
                        local_authentication: if wizard.local_auth {
                            LocalAuthentication::Required
                        } else {
                            LocalAuthentication::NotRequired
                        },
                    }));
                }
                if let ProfileSetupPrompt::RoamingKeySelection(selection) = prompt {
                    let index = selection.selected_index();
                    *prompt = ProfileSetupPrompt::Preparing;
                    return Some(Command::SelectRoamingKey(index));
                }
            }
            Self::Completed { .. } => return Some(Command::CloseWindow),
            Self::Editing {
                wizard,
                display_name,
                roaming_key,
                signature_algorithm,
                notice,
                page,
            } => {
                if let EditingPage::PasskeyNotFound(choice) = page {
                    match choice {
                        PasskeyNotFoundChoice::TryAnotherDevice => *page = EditingPage::Form,
                        PasskeyNotFoundChoice::CreateNewPasskey => {
                            wizard.page = WizardPage::preparation_page(wizard.location);
                            wizard.usb_method = UsbKeyMethod::Passkey;
                            *roaming_key = RoamingKeyChoice::CreateNew;
                            *page = EditingPage::Form;
                            *notice = Some(ProfileSetupNotice::NewPasskeyAfterFailedRecovery);
                            return None;
                        }
                    }
                }
                if display_name.trim().is_empty() {
                    *notice = Some(ProfileSetupNotice::MissingName);
                    return None;
                }
                if Profile::validate_display_name(display_name.trim()).is_err() {
                    use keyringd_core::application::{ApplicationError, OperationRejectionReason};
                    wizard.page = WizardPage::Name;
                    let error = ApplicationError::OperationRejected(
                        OperationRejectionReason::InvalidProfileName,
                    );
                    *notice = Some(ProfileSetupNotice::OperationFailed(error.user_message()));
                    return None;
                }
                match wizard.page {
                    WizardPage::Name => {
                        wizard.page = WizardPage::Intent;
                        return None;
                    }
                    WizardPage::Intent => {
                        if wizard.intent_selected {
                            wizard.page = WizardPage::Source;
                        }
                        return None;
                    }
                    WizardPage::Source
                        if wizard.location == RoamingKeyLocation::SecurityKey
                            || *roaming_key == RoamingKeyChoice::CreateNew =>
                    {
                        wizard.page = WizardPage::preparation_page(wizard.location);
                        return None;
                    }
                    WizardPage::UsbMethod | WizardPage::PhonePreparation => {
                        wizard.page = WizardPage::Source
                    }
                    WizardPage::Source => {}
                    _ => return None,
                }
                let request = ProfileSetupRequest {
                    display_name: display_name.trim().to_owned(),
                    roaming_key: match (*roaming_key, wizard.location, wizard.usb_method) {
                        (
                            RoamingKeyChoice::Existing,
                            RoamingKeyLocation::SecurityKey,
                            UsbKeyMethod::Piv,
                        ) => RoamingKeySetup::RecoverPiv,
                        (
                            RoamingKeyChoice::CreateNew,
                            RoamingKeyLocation::SecurityKey,
                            UsbKeyMethod::Piv,
                        ) => RoamingKeySetup::CreatePiv {
                            algorithm: wizard.piv_algorithm,
                        },
                        (RoamingKeyChoice::CreateNew, location, _) => {
                            RoamingKeySetup::CreatePasskey {
                                location,
                                signature_algorithm: wizard.passkey_signature_algorithm.clone(),
                            }
                        }
                        (RoamingKeyChoice::Existing, location, _) => {
                            RoamingKeySetup::RecoverPasskey {
                                location,
                                signature_algorithm: SshSignatureAlgorithm::SkEcdsaSha2NistP256,
                            }
                        }
                    },
                };
                *self = Self::Running {
                    display_name: request.display_name.clone(),
                    roaming_key: request.roaming_key.choice(),
                    wizard: wizard.clone(),
                    signature_algorithm: signature_algorithm.clone(),
                    progress: ProfileSetupProgress::Starting,
                    prompt: ProfileSetupPrompt::Hidden,
                };
                return Some(Command::Start(request));
            }
        }
        None
    }

    fn finish(
        &mut self,
        result: std::sync::Arc<Result<Profile, ProfileSetupFailure>>,
    ) -> Option<ProfileSetupWindowCommand> {
        let close_window = self.is_closing();
        let Self::Running {
            wizard,
            display_name,
            roaming_key,
            signature_algorithm,
            ..
        } = self
        else {
            return None;
        };
        *self = match result.as_ref() {
            Ok(profile) => Self::Completed {
                profile: Box::new(profile.clone()),
                window_error: None,
            },
            Err(failure) => {
                let page = if matches!(failure, ProfileSetupFailure::PasskeyNotFound) {
                    EditingPage::PasskeyNotFound(PasskeyNotFoundChoice::default())
                } else {
                    EditingPage::Form
                };
                let notice = match failure {
                    ProfileSetupFailure::Cancelled => ProfileSetupNotice::Cancelled,
                    ProfileSetupFailure::PasskeyNotFound => ProfileSetupNotice::PasskeyNotFound,
                    ProfileSetupFailure::Failed(operation_error) => {
                        ProfileSetupNotice::OperationFailed(
                            operation_error.report_user_error(&operation_error.user_message()),
                        )
                    }
                };
                Self::Editing {
                    wizard: WizardSettings {
                        page: if wizard.location == RoamingKeyLocation::SecurityKey {
                            WizardPage::UsbMethod
                        } else if wizard.page == WizardPage::Source
                            && *roaming_key == RoamingKeyChoice::CreateNew
                        {
                            WizardPage::preparation_page(wizard.location)
                        } else {
                            WizardPage::Source
                        },
                        signature_draft: None,
                        ..wizard.clone()
                    },
                    display_name: display_name.clone(),
                    roaming_key: if matches!(wizard.page, WizardPage::Device | WizardPage::Approval)
                    {
                        RoamingKeyChoice::Existing
                    } else {
                        *roaming_key
                    },
                    signature_algorithm: signature_algorithm.clone(),
                    notice: Some(notice),
                    page,
                }
            }
        };
        Some(ProfileSetupWindowCommand::OperationSettled { close_window })
    }

    fn key_operation(&mut self, command: KeyOperationCommand) -> Option<ProfileSetupWindowCommand> {
        use KeyOperationCommand as Command;
        if let Command::AcknowledgeStaleHybridDismissal(acknowledged) = command {
            return Some(ProfileSetupWindowCommand::Acknowledge(acknowledged));
        }
        if matches!(command, Command::CloseOperationStatus) {
            if self.accepts_interaction()
                && let Self::Running { prompt, .. } = self
                && !matches!(prompt, ProfileSetupPrompt::RoamingKeySelection(_))
            {
                *prompt = ProfileSetupPrompt::Preparing;
            }
            return Some(ProfileSetupWindowCommand::KeyOperation(command));
        }
        if !self.accepts_interaction() {
            return match command {
                Command::DismissHybridQr { acknowledged, .. } => {
                    Some(ProfileSetupWindowCommand::Acknowledge(acknowledged))
                }
                _ => None,
            };
        }
        let Self::Running {
            prompt,
            progress,
            roaming_key,
            wizard,
            ..
        } = self
        else {
            return None;
        };
        // Credential selection belongs to the setup lifecycle, not an authenticator view.
        if matches!(prompt, ProfileSetupPrompt::RoamingKeySelection(_)) {
            return match command {
                Command::DismissHybridQr { acknowledged, .. } => {
                    Some(ProfileSetupWindowCommand::Acknowledge(acknowledged))
                }
                _ => None,
            };
        }
        match command {
            Command::UpdateOperation { transport } => {
                *prompt = ProfileSetupPrompt::Authenticator {
                    transport,
                    stage: AuthenticatorPromptStage::Waiting,
                };
            }
            Command::PresentHybridQr {
                prompt_id,
                value,
                context: _,
                security_key_available,
                presented,
                unavailable,
                ..
            } => {
                // Recovery can skip public-key confirmation when largeBlob supplies it.
                // The prompt purpose follows progress rather than the QR request count.
                let context = match progress {
                    ProfileSetupProgress::Starting => match roaming_key {
                        RoamingKeyChoice::CreateNew => AuthenticatorPromptPurpose::CreatePasskey,
                        RoamingKeyChoice::Existing => {
                            AuthenticatorPromptPurpose::FindExistingPasskey
                        }
                    },
                    _ => Self::prompt_purpose(*progress, *roaming_key, UsbKeyMethod::Passkey)?,
                };
                *prompt = ProfileSetupPrompt::Hybrid(HybridPrompt {
                    operation_id: prompt_id.operation_id(),
                    value,
                    context,
                    unavailable,
                    security_key_available: security_key_available
                        && wizard.location != RoamingKeyLocation::PhoneOrTablet,
                });
                return Some(ProfileSetupWindowCommand::Acknowledge(presented));
            }
            Command::UpdateHybridAvailability { reason } => {
                let hybrid = match prompt {
                    ProfileSetupPrompt::Hybrid(hybrid) => Some(hybrid),
                    ProfileSetupPrompt::SecurityKeyActivationPending { fallback } => Some(fallback),
                    _ => None,
                };
                if let Some(hybrid) = hybrid {
                    hybrid.unavailable = Some(reason);
                }
            }
            Command::ShowAuthenticatorPrompt {
                transport,
                prompt_kind,
                ..
            } => {
                let after_pin = matches!(
                    prompt,
                    ProfileSetupPrompt::Pin { .. }
                        | ProfileSetupPrompt::Authenticator {
                            stage: AuthenticatorPromptStage::UserPresenceAfterPin,
                            ..
                        }
                ) && transport.as_str() == "usb"
                    && prompt_kind == AuthenticatorPromptKind::UserPresence;
                *prompt = ProfileSetupPrompt::Authenticator {
                    transport,
                    stage: if after_pin {
                        AuthenticatorPromptStage::UserPresenceAfterPin
                    } else {
                        AuthenticatorPromptStage::Prompt(prompt_kind)
                    },
                };
            }
            Command::DismissHybridQr { acknowledged, .. } => {
                if matches!(
                    prompt,
                    ProfileSetupPrompt::Hybrid(_)
                        | ProfileSetupPrompt::SecurityKeyActivationPending { .. }
                ) {
                    *prompt = ProfileSetupPrompt::Preparing;
                }
                return Some(ProfileSetupWindowCommand::Acknowledge(acknowledged));
            }
            Command::CancelOperation => {
                *prompt = ProfileSetupPrompt::Cancelling {
                    close_window: false,
                };
                return Some(ProfileSetupWindowCommand::CancelOperation);
            }
            Command::ActivateUsb(operation_id) => {
                return self.input(ProfileSetupEvent::UseSecurityKeyRequested(operation_id));
            }
            native => return Some(ProfileSetupWindowCommand::KeyOperation(native)),
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{key_operation::KeyOperationKind, pin_prompt_window::SecurityKeyPinPrompt};
    use ProfileSetupInteractionPresentation as Presentation;
    use keyringd_fido_client::{HybridTransportUnavailableReason, OperationId};
    use std::sync::Arc;

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Reject invalid names before choosing a Roaming Key" {
                verify "preserve input and allow correction at the character limit" {
                    let mut state = ProfileSetupWindowState::default();
                    for name in ["a".repeat(81), "bad\nname".to_owned()] {
                        state.update(ProfileSetupEvent::NameChanged(name.clone()).into());
                        assert!(state.update(ProfileSetupEvent::SetupRequested.into()).is_none());
                        assert_eq!(state.page(), WizardPage::Name);
                        assert_eq!(state.name(), name);
                        assert!(state.error().is_some());
                    }
                    let valid = format!(" {} ", "名".repeat(80));
                    state.update(ProfileSetupEvent::NameChanged(valid).into());
                    assert!(state.error().is_none());
                    assert!(state.update(ProfileSetupEvent::SetupRequested.into()).is_none());
                    assert_eq!(state.page(), WizardPage::Intent);
                }
            }
            case "Signature settings isolate the draft from the underlying wizard" {
                verify "cancel discards the draft and only an explicit apply changes the next initial selection" {
                    use ProfileSetupEvent as Input;
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(Input::NameChanged("Work".into()).into());
                    state.update(Input::SignatureSettingsRequested.into());
                    state.update(Input::SignatureChoiceChanged(1).into());
                    state.update(Input::SignatureChoiceChanged(2).into());
                    assert!(state.update(Input::SetupRequested.into()).is_none());
                    state.update(Input::BackRequested.into());
                    assert_eq!(state.page(), WizardPage::UsbMethod);
                    assert_eq!(state.signature_draft().unwrap().selected(), Some(1));
                    assert_eq!(state.signature_settings(), Some(SignatureSettings::Passkey(SshSignatureAlgorithm::SkEcdsaSha2NistP256)));
                    state.update(Input::SignatureSettingsCancelled.into());
                    state.update(Input::SignatureSettingsApplied.into());
                    assert!(state.signature_draft().is_none());
                    state.update(Input::SignatureSettingsRequested.into());
                    assert_eq!(state.signature_draft().unwrap().selected(), Some(0));
                    state.update(Input::SignatureChoiceChanged(1).into());
                    state.update(Input::SignatureSettingsApplied.into());
                    assert_eq!(state.signature_settings(), Some(SignatureSettings::Passkey(SshSignatureAlgorithm::SkEcdsaSha2NistP384)));
                    assert!(state.signature_draft().is_none());
                    state.update(Input::SignatureSettingsRequested.into());
                    assert_eq!(state.signature_draft().unwrap().selected(), Some(1));
                }
            }
            case "USB creation chooses a method before starting one execution" {
                verify "confirm PIV creation on the method page and show device instructions" {
                    use ProfileSetupEvent as Input;
                    let mut state=ProfileSetupWindowState::source_form();
                    state.update(Input::NameChanged("Work".into()).into());
                    state.update(Input::BackRequested.into());
                    assert_eq!(state.page(),WizardPage::Source);
                    assert!(!state.can_edit_signature());
                    assert!(state.update(Input::SetupRequested.into()).is_none());
                    assert_eq!(state.page(),WizardPage::UsbMethod);
                    state.update(Input::UsbMethodSelected(UsbKeyMethod::Piv).into());
                    state.update(Input::SignatureSettingsRequested.into());
                    state.update(Input::SignatureChoiceChanged(1).into());
                    state.update(Input::SignatureSettingsApplied.into());
                    state.update(Input::UsbMethodSelected(UsbKeyMethod::Passkey).into());
                    assert_eq!(state.signature_settings(), Some(SignatureSettings::Passkey(SshSignatureAlgorithm::SkEcdsaSha2NistP256)));
                    state.update(Input::UsbMethodSelected(UsbKeyMethod::Piv).into());
                    assert_eq!(state.submit_label(), "Create PIV Key");
                    assert!(state.guidance().contains("stays on the YubiKey"));
                    assert!(matches!(state.update(Input::SetupRequested.into()),Some(ProfileSetupWindowCommand::Start(ProfileSetupRequest{roaming_key:RoamingKeySetup::CreatePiv{algorithm:keyringd_core::model::roaming_key::PivKeyAlgorithm::EccP384},..}))));
                    use keyringd_core::service::PivWaitReason::*;
                    for (reason, instruction) in [(NotConnected, "Connect"), (Multiple, "Unplug"), (Disabled, "Enable"), (Unsupported, "Use"), (Unavailable, "Close")] {
                        state.update(ProfileSetupWindowEvent::Progressed(ProfileSetupProgress::WaitingForPiv { reason }));
                        assert!(state.roaming_key_selection().is_none());
                        assert!(state.interaction_presentation().stage_description().starts_with(instruction));
                    }
                    state.update(ProfileSetupWindowEvent::DeviceConfigurationRequested);
                    assert!(state.configuring_device());
                }
            }
            case "USB recovery chooses the method before starting discovery" {
                verify "only list PIV keys for PIV recovery and keep the selected method for approval" {
                    use ProfileSetupEvent as Input;
                    for method in [UsbKeyMethod::Passkey, UsbKeyMethod::Piv] {
                        let mut state = ProfileSetupWindowState::default();
                        state.update(Input::NameChanged("Work".into()).into());
                        state.update(Input::SetupRequested.into());
                        state.update(Input::RoamingKeyChanged(RoamingKeyChoice::Existing).into());
                        state.update(Input::SetupRequested.into());
                        state.update(Input::LocationChanged(RoamingKeyLocation::SecurityKey).into());
                        assert!(state.update(Input::SetupRequested.into()).is_none());
                        assert_eq!(state.page(), WizardPage::UsbMethod);
                        assert!(!state.can_edit_signature());
                        state.update(Input::UsbMethodSelected(method).into());
                        let Some(ProfileSetupWindowCommand::Start(request)) = state.update(Input::SetupRequested.into()) else {
                            panic!("expected recovery");
                        };
                        let purpose = match method {
                            UsbKeyMethod::Piv => {
                                assert_eq!(request.roaming_key, RoamingKeySetup::RecoverPiv);
                                assert_eq!(state.operation_purpose(), None);
                                let labels = vec!["First".to_owned(), "Second".to_owned()];
                                state.update(ProfileSetupWindowEvent::RoamingKeySelectionRequested(labels.clone()));
                                assert_eq!(state.roaming_key_selection().unwrap().labels(), labels);
                                state.update(Input::RoamingKeyChoiceChanged(1).into());
                                assert!(matches!(state.update(Input::RoamingKeySelectionConfirmed.into()),
                                    Some(ProfileSetupWindowCommand::SelectRoamingKey(1))));
                                AuthenticatorPromptPurpose::ApproveWithPiv
                            }
                            UsbKeyMethod::Passkey => {
                                assert!(matches!(request.roaming_key, RoamingKeySetup::RecoverPasskey { location: RoamingKeyLocation::SecurityKey, .. }));
                                AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey
                            }
                        };
                        state.update(ProfileSetupWindowEvent::Progressed(ProfileSetupProgress::ProvisioningDeviceKey));
                        assert_eq!(state.operation_purpose(), Some(purpose));
                    }
                }
            }
            case "PIV setup stays in the active execution" {
                verify "allow Back until the PIN is submitted and proceed to device configuration" {
                    use ProfileSetupEvent as Input;
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(Input::NameChanged("Work".into()).into());
                    state.update(Input::UsbMethodSelected(UsbKeyMethod::Piv).into());
                    assert!(matches!(state.update(Input::SetupRequested.into()), Some(ProfileSetupWindowCommand::Start(_))));
                    state.update(ProfileSetupWindowEvent::Progressed(ProfileSetupProgress::WaitingForPiv {
                        reason: keyringd_core::service::PivWaitReason::NotConnected,
                    }));
                    let id = request_id(3);
                    state.update(ProfileSetupWindowEvent::PinRequested {
                        request_id: id,
                        prompt: SecurityKeyPinPrompt::NewPiv,
                    });
                    let view = state.interaction_presentation();
                    assert!(!matches!(state.progress(), Some(ProfileSetupProgress::WaitingForPiv { .. })));
                    assert_eq!(view.stage_title(), "Set up PIV on your YubiKey");
                    assert_eq!(view.pin_prompt().unwrap().submit_label(), "Set Up PIV");
                    assert!(state.can_go_back());
                    let response = state.update(Input::PinCompleted {
                        request_id: id,
                        command: PinPromptCommand::Submit("567890".into()),
                    }.into());
                    assert!(matches!(response, Some(ProfileSetupWindowCommand::RespondPin { request_id, .. }) if request_id == id));
                    assert!(!state.can_go_back());
                    assert!(state.update(Input::BackRequested.into()).is_none());
                    state.update(ProfileSetupWindowEvent::DeviceConfigurationRequested);
                    assert!(state.configuring_device());
                }
            }
            case "A single running setup receives the Device Key configuration exactly once" {
                verify "require explicit choices, keep format defaults separate and retry from recovery" {
                    use ProfileSetupEvent as Input;
                    let mut state = ProfileSetupWindowState::default();
                    assert_eq!(state.page(), WizardPage::Name);
                    assert!(!state.can_go_back());
                    assert!(!state.can_start());
                    state.update(Input::NameChanged("Work".into()).into());
                    assert!(state.update(Input::SetupRequested.into()).is_none());
                    assert_eq!(state.page(), WizardPage::Intent);
                    assert_eq!(state.name(), "Work");
                    assert_eq!(state.steps(), [("Name", StepStatus::Completed), ("Roaming Key", StepStatus::Current), ("Device Key", StepStatus::Upcoming)]);
                    assert!(!state.can_start());
                    state.update(Input::RoamingKeyChanged(RoamingKeyChoice::CreateNew).into());
                    state.update(Input::SetupRequested.into());
                    assert_eq!(state.page(), WizardPage::Source);
                    assert_eq!(state.location(), RoamingKeyLocation::PhoneOrTablet);
                    assert!(state.can_start());
                    assert!(!state.can_edit_signature());
                    assert!(state.update(Input::SetupRequested.into()).is_none());
                    assert_eq!(state.page(), WizardPage::PhonePreparation);
                    assert_eq!(state.submit_label(),"Show QR Code");
                    state.update(Input::SignatureSettingsRequested.into());
                    assert_eq!(state.signature_draft().unwrap().selected(), Some(0));
                    state.update(Input::SignatureChoiceChanged(1).into());
                    state.update(Input::SignatureSettingsApplied.into());
                    assert_eq!(state.signature_settings(), Some(SignatureSettings::Passkey(SshSignatureAlgorithm::SkEcdsaSha2NistP384)));
                    state.update(Input::BackRequested.into());
                    assert_eq!(state.page(),WizardPage::Source);
                    state.update(Input::BackRequested.into());
                    assert_eq!(state.page(), WizardPage::Intent);
                    state.update(Input::SetupRequested.into());
                    assert!(state.update(Input::SetupRequested.into()).is_none());
                    assert!(matches!(state.update(Input::SetupRequested.into()),
                        Some(ProfileSetupWindowCommand::Start(ProfileSetupRequest {
                            roaming_key: RoamingKeySetup::CreatePasskey{location: RoamingKeyLocation::PhoneOrTablet, signature_algorithm: SshSignatureAlgorithm::SkEcdsaSha2NistP384}, ..
                        }))));
                    state.update(ProfileSetupWindowEvent::DeviceConfigurationRequested);
                    assert!(state.is_running() && state.configuring_device());
                    assert_eq!(state.steps()[2].1, StepStatus::Current);
                    assert_eq!(state.screen(), ProfileSetupScreen::Form);
                    assert!(!state.can_go_back());
                    assert_eq!(state.signature_algorithm(), SshSignatureAlgorithm::EcdsaSha2NistP256);
                    assert!(state.update(Input::BackRequested.into()).is_none());
                    state.update(Input::LocalAuthenticationToggled.into());
                    state.update(Input::SignatureSettingsRequested.into());
                    state.update(Input::SignatureChoiceChanged(1).into());
                    assert_eq!(state.signature_algorithm(),SshSignatureAlgorithm::EcdsaSha2NistP256);
                    state.update(Input::SignatureSettingsApplied.into());
                    assert!(matches!(state.update(Input::SetupRequested.into()),
                        Some(ProfileSetupWindowCommand::ConfigureDeviceKey(DeviceKeySetupConfig {
                            signature_algorithm: SshSignatureAlgorithm::EcdsaSha2NistP384,
                            local_authentication: LocalAuthentication::Required,
                        }))));
                    assert!(state.update(Input::SetupRequested.into()).is_none());
                    assert!(state.update(Input::BackRequested.into()).is_none());
                    assert_eq!(state.page(), WizardPage::Approval);
                    state.update(ProfileSetupWindowEvent::Finished(Arc::new(Err(
                        ProfileSetupFailure::Failed(ApplicationError::InvariantViolation("approval failed".into()))
                    ))));
                    assert_eq!(state.submit_label(), "Try again");
                    assert!(state.local_auth());
                    assert_eq!(state.signature_algorithm(), SshSignatureAlgorithm::EcdsaSha2NistP384);
                    assert!(matches!(state.update(Input::SetupRequested.into()),
                        Some(ProfileSetupWindowCommand::Start(ProfileSetupRequest {
                            roaming_key: RoamingKeySetup::RecoverPasskey{location: RoamingKeyLocation::PhoneOrTablet,..}, ..
                        }))));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Phone setup stays on the selected transport even when USB is available" {
                verify "hide and reject the USB switch for an explicit phone selection" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".into()).into());
                    state.update(ProfileSetupEvent::LocationChanged(RoamingKeyLocation::PhoneOrTablet).into());
                    assert!(state.update(ProfileSetupEvent::SetupRequested.into()).is_none());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    state.update(ProfileSetupWindowEvent::Progressed(ProfileSetupProgress::CreatingPasskey));
                    state.update(key(KeyOperationCommand::PresentHybridQr {
                        prompt_id: interaction_id(1),
                        presented: tokio::sync::oneshot::channel().0,
                        replace_active: false,
                        value: "FIDO:/test".into(),
                        context: None,
                        unavailable: None,
                        security_key_available: true,
                    }));
                    assert!(!state.can_edit_signature());
                    assert!(matches!(state.interaction_presentation(), Presentation::HybridQr(qr) if !qr.security_key_available));
                    assert!(state.update(ProfileSetupEvent::UseSecurityKeyRequested(OperationId::new(1)).into()).is_none());
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Interaction snapshot follows prompt changes and hides during selection" {
                verify "expose the current prompt in the snapshot and hide it during candidate selection" {
                    let mut state = ProfileSetupWindowState::source_form();
                    assert!(matches!(
                        state.interaction_presentation(),
                        Presentation::Hidden
                    ));
                    state.update(ProfileSetupEvent::NameChanged("Work".into()).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    state.update(ProfileSetupWindowEvent::Progressed(
                        ProfileSetupProgress::CreatingPasskey,
                    ));
                    state.update(key(KeyOperationCommand::PresentHybridQr { prompt_id: interaction_id(1), presented: tokio::sync::oneshot::channel().0, replace_active: false,
                            value: "FIDO:/test".into(),
                            context: None,
                            unavailable: None,
                            security_key_available: true,
                        }));
                    let presentation = state.interaction_presentation();
                    assert_eq!(
                        presentation.purpose(),
                        Some(&AuthenticatorPromptPurpose::CreatePasskey)
                    );
                    assert!(
                        matches!(presentation, Presentation::HybridQr(qr) if qr.value == "FIDO:/test" && qr.security_key_available)
                    );
                    state.update(ProfileSetupWindowEvent::PinRequested { request_id: request_id(1), prompt: crate::pin_prompt_window::SecurityKeyPinPrompt::Existing {
                            reason: "Enter PIN".into(),
                            attempts_left: Some(2),
                        } });
                    assert!(
                        matches!(state.interaction_presentation(), Presentation::SecurityKeyPin { request: SecurityKeyPinPrompt::Existing { attempts_left: Some(2), .. }, .. })
                    );
                    state.update(ProfileSetupWindowEvent::RoamingKeySelectionRequested(vec!["Work".into()]));
                    assert!(matches!(
                        state.interaction_presentation(),
                        Presentation::Hidden
                    ));
                    state.update(ProfileSetupEvent::BackRequested.into());
                    assert!(matches!(
                        state.interaction_presentation(),
                        Presentation::Cancelling
                    ));
                    assert_eq!(
                        state.interaction_presentation().description(),
                        text::PROFILE_SETUP_CANCELLING_DESCRIPTION
                    );
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Passkey step context follows profile setup progress for both paths" {
                verify "associate each registration or recovery state with its expected Passkey prompt" {
                    use crate::key_operation::AuthenticatorPromptPurpose;

                    for (choice, steps) in [
                        (
                            RoamingKeyChoice::CreateNew,
                            vec![
                                (
                                    ProfileSetupProgress::CreatingPasskey,
                                    AuthenticatorPromptPurpose::CreatePasskey,
                                ),
                                (
                                    ProfileSetupProgress::ProvisioningDeviceKey,
                                    AuthenticatorPromptPurpose::AuthorizeWithNewPasskey,
                                ),
                            ],
                        ),
                        (
                            RoamingKeyChoice::Existing,
                            vec![
                                (
                                    ProfileSetupProgress::DiscoveringPasskey,
                                    AuthenticatorPromptPurpose::FindExistingPasskey,
                                ),
                                (
                                    ProfileSetupProgress::RecoveringPasskeyPublicKey,
                                    AuthenticatorPromptPurpose::RecoverPasskeyPublicKey,
                                ),
                                (
                                    ProfileSetupProgress::ProvisioningDeviceKey,
                                    AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey,
                                ),
                            ],
                        ),
                    ] {
                        let mut state = ProfileSetupWindowState::source_form();
                        state.update(ProfileSetupEvent::NameChanged("Work".to_owned()).into());
                        state.update(ProfileSetupEvent::RoamingKeyChanged(choice).into());
                        state.update(ProfileSetupEvent::SetupRequested.into());
                        assert_eq!(state.operation_purpose(), None);
                        for (progress, expected) in steps {
                            state.update(ProfileSetupWindowEvent::Progressed(progress));
                            assert_eq!(state.operation_purpose(), Some(expected));
                        }
                        state.update(ProfileSetupWindowEvent::Progressed(
                            ProfileSetupProgress::CommittingProfile,
                        ));
                        assert_eq!(state.operation_purpose(), None);
                    }
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Selected key presence replaces the pin prompt" {
                verify "show the chosen key's presence prompt and clear the preceding PIN prompt" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".to_owned()).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    state.update(ProfileSetupWindowEvent::PinRequested { request_id: request_id(1), prompt: SecurityKeyPinPrompt::Existing {
                            reason: "Enter PIN".to_owned(),
                            attempts_left: Some(8),
                        } });

                    state.update(key(KeyOperationCommand::ShowAuthenticatorPrompt { operation: KeyOperationKind::ProfileSetup { roaming_key: RoamingKeyChoice::CreateNew },
                            transport: AuthenticatorTransport::usb(),
                            prompt_kind: AuthenticatorPromptKind::UserPresence,
                        }));

                    assert!(matches!(
                        state.prompt(),
                        ProfileSetupPrompt::Authenticator {
                            transport,
                            stage: AuthenticatorPromptStage::UserPresenceAfterPin,
                        } if transport.as_str() == "usb"
                    ));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Submitting pin shows security key presence" {
                verify "replace PIN entry with the touch-instruction screen after submit" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".to_owned()).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    state.update(ProfileSetupWindowEvent::PinRequested { request_id: request_id(1), prompt: SecurityKeyPinPrompt::Existing {
                            reason: "Enter PIN".to_owned(),
                            attempts_left: Some(8),
                        } });

                    state.update(ProfileSetupEvent::PinCompleted { request_id: request_id(1), command: PinPromptCommand::Submit("1234".into()) }.into());

                    state.update(key(KeyOperationCommand::ShowAuthenticatorPrompt {
                        operation: KeyOperationKind::ProfileSetup {
                            roaming_key: RoamingKeyChoice::CreateNew,
                        },
                        transport: AuthenticatorTransport::usb(),
                        prompt_kind: AuthenticatorPromptKind::UserPresence,
                    }));

                    assert!(matches!(
                        state.prompt(),
                        ProfileSetupPrompt::Authenticator {
                            transport,
                            stage: AuthenticatorPromptStage::UserPresenceAfterPin,
                        } if transport.as_str() == "usb"
                    ));
                    assert!(matches!(
                        state.interaction_presentation(),
                        Presentation::AuthenticatorPrompt {
                            transport,
                            stage: AuthenticatorPromptStage::UserPresenceAfterPin,
                            ..
                        }
                            if transport.as_str() == "usb"
                    ));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Choosing security key replaces qr page even when qr remains available" {
                verify "show security-key instructions immediately after the user switches from QR" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".to_owned()).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    state.update(key(KeyOperationCommand::PresentHybridQr { prompt_id: interaction_id(1), presented: tokio::sync::oneshot::channel().0, replace_active: false,
                            value: "FIDO:/test".to_owned(),
                            context: None,
                            unavailable: None,
                            security_key_available: true,
                        }));
                    assert!(matches!(state.interaction_presentation(), Presentation::HybridQr(_)));

                    assert!(matches!(
                        state.update(ProfileSetupEvent::UseSecurityKeyRequested(
                            keyringd_fido_client::OperationId::new(1)
                        ).into()),
                        Some(ProfileSetupWindowCommand::UseUsb(operation_id)) if operation_id == keyringd_fido_client::OperationId::new(1)
                    ));
                    assert!(matches!(
                        state.interaction_presentation(),
                        Presentation::AuthenticatorPrompt {
                            transport,
                            stage: AuthenticatorPromptStage::Waiting,
                            ..
                        }
                            if transport.as_str() == "usb"
                    ));
                    assert!(
                        state
                            .update(ProfileSetupEvent::UseSecurityKeyRequested(
                                keyringd_fido_client::OperationId::new(1)
                            ).into())
                            .is_none()
                    );

                    state.update(ProfileSetupWindowEvent::SecurityKeyActivationRejected);
                    assert!(matches!(state.interaction_presentation(), Presentation::HybridQr(_)));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Later hybrid steps cannot offer a security key switch" {
                verify "suppress USB switching after a Hybrid authenticator has been selected" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".to_owned()).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    state.update(ProfileSetupWindowEvent::Progressed(
                        ProfileSetupProgress::ProvisioningDeviceKey,
                    ));
                    state.update(key(KeyOperationCommand::PresentHybridQr { prompt_id: interaction_id(1), presented: tokio::sync::oneshot::channel().0, replace_active: false,
                            value: "FIDO:/later".to_owned(),
                            context: None,
                            unavailable: None,
                            security_key_available: true,
                        }));
                    assert!(matches!(state.interaction_presentation(), Presentation::HybridQr(_)));
                    assert!(
                        state
                            .update(ProfileSetupEvent::UseSecurityKeyRequested(
                                keyringd_fido_client::OperationId::new(1)
                            ).into())
                            .is_none()
                    );
                    assert!(matches!(state.interaction_presentation(), Presentation::HybridQr(_)));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Passkey not found choices keep retry and new key distinct" {
                verify "map the two choices to separate recovery and creation actions" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".to_owned()).into());
                    state.update(ProfileSetupEvent::RoamingKeyChanged(RoamingKeyChoice::Existing).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    state.update(ProfileSetupWindowEvent::Finished(std::sync::Arc::new(Err(
                        ProfileSetupFailure::PasskeyNotFound,
                    ))));
                    assert_eq!(
                        state.editing_page(),
                        Some(EditingPage::PasskeyNotFound(
                            PasskeyNotFoundChoice::TryAnotherDevice
                        ))
                    );

                    let retry = state.update(ProfileSetupEvent::PasskeyNotFoundChoiceConfirmed.into());
                    assert!(matches!(
                        retry,
                        Some(ProfileSetupWindowCommand::Start(ProfileSetupRequest {
                            roaming_key: RoamingKeySetup::RecoverPasskey { location: RoamingKeyLocation::SecurityKey, .. },
                            ..
                        }))
                    ));

                    state.update(ProfileSetupWindowEvent::Finished(std::sync::Arc::new(Err(
                        ProfileSetupFailure::PasskeyNotFound,
                    ))));
                    state.update(ProfileSetupEvent::PasskeyNotFoundChoiceChanged(
                        PasskeyNotFoundChoice::CreateNewPasskey,
                    ).into());
                    let create = state.update(ProfileSetupEvent::PasskeyNotFoundChoiceConfirmed.into());
                    assert!(create.is_none());
                    assert_eq!(state.editing_page(), Some(EditingPage::Form));
                    assert!(matches!(
                        state,
                        ProfileSetupWindowState::Editing {
                            roaming_key: RoamingKeyChoice::CreateNew,
                            ..
                        }
                    ));
                    assert!(matches!(
                        state.notice(),
                        Some(ProfileSetupNotice::NewPasskeyAfterFailedRecovery)
                    ));
                    assert!(state.notice().is_some_and(ProfileSetupNotice::is_warning));
                    assert!(state.error().is_none());
                    state.update(ProfileSetupEvent::NameChanged("Work laptop".to_owned()).into());
                    assert!(matches!(
                        state.notice(),
                        Some(ProfileSetupNotice::NewPasskeyAfterFailedRecovery)
                    ));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Start is synchronous and duplicate requests do not start another operation" {
                verify "enter the running state before dispatch and ignore a second start event" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged(" Work ".into()).into());
                    assert!(matches!(
                        state.update(ProfileSetupEvent::SetupRequested.into()),
                        Some(ProfileSetupWindowCommand::Start(_))
                    ));
                    assert!(state.is_running());
                    assert!(state.update(ProfileSetupEvent::SetupRequested.into()).is_none());
                    state.update(ProfileSetupEvent::NameChanged("changed".into()).into());
                    assert_eq!(state.name(), "Work");
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Cancellation ignores late prompts until cleanup finishes" {
                verify "ignore new prompts after cancellation and wait for cleanup before leaving the running state" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".into()).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    state.update(ProfileSetupEvent::BackRequested.into());
                    state.update(ProfileSetupWindowEvent::RoamingKeySelectionRequested(vec!["Work".into()]));
                    state.update(ProfileSetupWindowEvent::Progressed(
                        ProfileSetupProgress::CreatingPasskey,
                    ));
                    assert_eq!(state.screen(), ProfileSetupScreen::Cancelling);
                    assert!(state.roaming_key_selection().is_none());
                    assert_eq!(state.progress(), Some(ProfileSetupProgress::Starting));
                    assert!(state.update(ProfileSetupEvent::SetupRequested.into()).is_none());
                    state.update(ProfileSetupWindowEvent::Finished(std::sync::Arc::new(Err(
                        ProfileSetupFailure::Cancelled,
                    ))));
                    assert_eq!(state.screen(), ProfileSetupScreen::Form);
                    assert_eq!(state.name(), "Work");
                    assert!(matches!(
                        state.notice(),
                        Some(ProfileSetupNotice::Cancelled)
                    ));
                    // A queued progress callback must not restore the old operation.
                    state.update(ProfileSetupWindowEvent::Progressed(
                        ProfileSetupProgress::CreatingPasskey,
                    ));
                    assert!(state.progress().is_none());
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Failure retains settings for retry and late completion is ignored" {
                verify "restore the editable request and ignore additional completion events" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".into()).into());
                    state.update(ProfileSetupEvent::RoamingKeyChanged(RoamingKeyChoice::Existing).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    state.update(ProfileSetupWindowEvent::DeviceConfigurationRequested);
                    state.update(ProfileSetupEvent::SignatureSettingsRequested.into());
                    state.update(ProfileSetupEvent::SignatureChoiceChanged(2).into());
                    state.update(ProfileSetupEvent::SignatureSettingsApplied.into());
                    state.update(ProfileSetupWindowEvent::Finished(std::sync::Arc::new(Err(
                        ProfileSetupFailure::Failed(ApplicationError::InvariantViolation("test failure".into())),
                    ))));
                    assert_eq!(state.signature_algorithm(), SshSignatureAlgorithm::SkEcdsaSha2NistP256);
                    assert_eq!(state.roaming_key(), RoamingKeyChoice::Existing);
                    let settled = state.clone();
                    state.update(ProfileSetupWindowEvent::Finished(std::sync::Arc::new(Err(
                        ProfileSetupFailure::Cancelled,
                    ))));
                    assert!(state == settled);
                    assert!(matches!(
                        state.update(ProfileSetupEvent::SetupRequested.into()),
                        Some(ProfileSetupWindowCommand::Start(ProfileSetupRequest {
                            roaming_key: RoamingKeySetup::RecoverPasskey { location: RoamingKeyLocation::SecurityKey, .. },
                            ..
                        }))
                    ));
                }
            }
        }
    }

    fn failed_form() -> ProfileSetupWindowState {
        let mut state = ProfileSetupWindowState::source_form();
        state.update(ProfileSetupEvent::NameChanged("Work".into()).into());
        state.update(ProfileSetupEvent::SetupRequested.into());
        state.update(ProfileSetupWindowEvent::Finished(std::sync::Arc::new(Err(
            ProfileSetupFailure::Failed(ApplicationError::ProfileRepository(
                std::io::Error::other("disk unavailable"),
            )),
        ))));
        state
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Unchanged form values preserve error and allow retry" {
                verify "retain the failed form's error when the same values are submitted" {
                    let mut state = failed_form();
                    let notice = state.notice().cloned();
                    assert!(matches!(
                        notice,
                        Some(ProfileSetupNotice::OperationFailed(_))
                    ));
                    for event in [
                        ProfileSetupEvent::NameChanged("Work".into()),
                        ProfileSetupEvent::RoamingKeyChanged(RoamingKeyChoice::CreateNew),
                        ProfileSetupEvent::SignatureSettingsRequested,
                        ProfileSetupEvent::SignatureSettingsApplied,
                    ] {
                        state.update(event.into());
                        assert!(state.notice() == notice.as_ref());
                    }
                    assert!(matches!(
                        state.update(ProfileSetupEvent::SetupRequested.into()),
                        Some(ProfileSetupWindowCommand::Start(request))
                            if request.display_name == "Work" && request.roaming_key.choice() == RoamingKeyChoice::CreateNew
                    ));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Actual form edits clear the previous error" {
                verify "remove the displayed setup error when a field value changes" {
                    for event in [
                        ProfileSetupEvent::NameChanged("Personal".into()),
                        ProfileSetupEvent::RoamingKeyChanged(RoamingKeyChoice::Existing),
                    ] {
                        let mut state = failed_form();
                        state.update(event.into());
                        assert!(state.notice().is_none());
                    }
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Start Setup with a valid request and issue a command" {
                given "Prepare ProfileSetupWindowState, ProfileSetupEvent, RoamingKeyChoice" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged(" Work ".to_owned()).into());
                    state.update(ProfileSetupEvent::RoamingKeyChanged(RoamingKeyChoice::Existing).into());
                }
                when "Call State.Update" {
                    let command = state.update(ProfileSetupEvent::SetupRequested.into());
                }
                then "Start Setup with a valid request and issue a command" {
                    assert!(matches!(
                        command,
                        Some(ProfileSetupWindowCommand::Start(ProfileSetupRequest {
                            display_name,
                            roaming_key: RoamingKeySetup::RecoverPasskey { location: RoamingKeyLocation::SecurityKey, .. },
                            ..
                        })) if display_name == "Work"
                    ));
                    assert!(state.is_running());
                }
            }
            case "Do not issue commands with an empty name to keep it edited" {
                given "Prepare ProfileSetupWindowState" {
                    let mut state = ProfileSetupWindowState::source_form();
                }
                when "Call State.Update" {
                    let command = state.update(ProfileSetupEvent::SetupRequested.into());
                }
                then "Do not issue commands with an empty name to keep it edited" {
                    assert!(command.is_none());
                    assert!(matches!(
                        state.notice(),
                        Some(ProfileSetupNotice::MissingName)
                    ));
                }
            }
            case "Display the guide page in Wizard when Passkey is missing" {
                given "Prepare ProfileSetupWindowState, ProfileSetUpEvent" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".to_owned()).into());
                    state.update(ProfileSetupEvent::RoamingKeyChanged(RoamingKeyChoice::Existing).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                }
                when "Call State.Update" {
                    let command = state.update(ProfileSetupWindowEvent::Finished(std::sync::Arc::new(Err(
                        ProfileSetupFailure::PasskeyNotFound,
                    ))));
                }
                then "When Passkey is missing, go to the guide page and notify the end of the operation" {
                    assert!(matches!(
                        command,
                        Some(ProfileSetupWindowCommand::OperationSettled {
                            close_window: false,
                        })
                    ));
                    assert_eq!(
                        state.editing_page(),
                        Some(EditingPage::PasskeyNotFound(
                            PasskeyNotFoundChoice::TryAnotherDevice
                        ))
                    );
                    assert!(matches!(
                        state.notice(),
                        Some(ProfileSetupNotice::PasskeyNotFound)
                    ));
                }
            }
            case "The Key Operation display is owned by the Profile Setup Window State" {
                given "Prepare ProfileSetupWindowState, ProfileSetUpEvent" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".to_owned()).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                }
                when "Get a Hybrid QR Display Notification" {
                    state.update(key(KeyOperationCommand::UpdateOperation { transport: AuthenticatorTransport::hybrid() }));
                    state.update(key(KeyOperationCommand::PresentHybridQr { prompt_id: interaction_id(1), presented: tokio::sync::oneshot::channel().0, replace_active: false,
                            value: "FIDO:/test".to_owned(),
                            context: None,
                            unavailable: None,
                            security_key_available: true,
                        }));
                }
                then "The Hybrid QR is displayed." {
                    assert!(matches!(
                        state.prompt(),
                        ProfileSetupPrompt::Hybrid(HybridPrompt {
                            value,
                            unavailable: None,
                            ..
                        }) if value == "FIDO:/test"
                    ));
                }
                when "Get notifications that Bluetooth is disabled" {
                    state.update(key(KeyOperationCommand::UpdateHybridAvailability { reason: keyringd_fido_client::HybridTransportUnavailableReason::BluetoothDisabled }));
                }
                then "The Hybrid QR availability is updated." {
                    assert!(matches!(
                        state.prompt(),
                        ProfileSetupPrompt::Hybrid(HybridPrompt {
                            unavailable: Some(
                                keyringd_fido_client::HybridTransportUnavailableReason::BluetoothDisabled
                            ),
                            ..
                        })
                    ));
                }
                when "Switch from Hybrid to the security key" {
                    assert!(matches!(
                        state.update(ProfileSetupEvent::UseSecurityKeyRequested(OperationId::new(1)).into()),
                        Some(ProfileSetupWindowCommand::UseUsb(operation)) if operation == OperationId::new(1)
                    ));
                    assert!(matches!(
                        state.prompt(),
                        ProfileSetupPrompt::SecurityKeyActivationPending { .. }
                    ));
                    state.update(key(KeyOperationCommand::DismissHybridQr {
                        prompt_id: interaction_id(1),
                        acknowledged: tokio::sync::oneshot::channel().0,
                    }));
                    state.update(key(KeyOperationCommand::UpdateOperation {
                        transport: AuthenticatorTransport::usb(),
                    }));
                    state.update(key(KeyOperationCommand::ShowAuthenticatorPrompt { operation: KeyOperationKind::ProfileSetup { roaming_key: RoamingKeyChoice::CreateNew },
                            transport: AuthenticatorTransport::usb(),
                            prompt_kind: AuthenticatorPromptKind::UserPresence,
                        }));
                }
                then "The security-key prompt replaces the Hybrid QR." {
                    assert!(matches!(
                        state.prompt(),
                        ProfileSetupPrompt::Authenticator {
                            transport,
                            stage: AuthenticatorPromptStage::Prompt(
                                AuthenticatorPromptKind::UserPresence
                            ),
                        } if transport.as_str() == "usb"
                    ));
                }
                then "After the authentication is finished, return to the ready display for the next process." {
                    state.update(key(KeyOperationCommand::CloseOperationStatus));
                    assert!(matches!(state.prompt(), ProfileSetupPrompt::Preparing));
                }
            }
        }
    }

    fn request_id(sequence: u64) -> crate::key_operation::KeyInteractionId {
        interaction_id(sequence).into()
    }

    fn interaction_id(sequence: u64) -> keyringd_fido_client::InteractionId {
        keyringd_fido_client::InteractionId::new(OperationId::new(1), sequence)
    }

    fn running() -> ProfileSetupWindowState {
        let mut state = ProfileSetupWindowState::source_form();
        state.update(ProfileSetupEvent::NameChanged("Work".into()).into());
        assert!(matches!(
            state.update(ProfileSetupEvent::SetupRequested.into()),
            Some(ProfileSetupWindowCommand::Start(_))
        ));
        assert!(
            state
                .update(ProfileSetupEvent::SetupRequested.into())
                .is_none()
        );
        state
    }
    fn finished() -> ProfileSetupWindowEvent {
        ProfileSetupWindowEvent::Finished(Arc::new(Err(ProfileSetupFailure::Cancelled)))
    }
    fn pin(request_id: crate::key_operation::KeyInteractionId) -> ProfileSetupWindowEvent {
        ProfileSetupWindowEvent::PinRequested {
            request_id,
            prompt: SecurityKeyPinPrompt::Existing {
                reason: "Enter PIN".into(),
                attempts_left: Some(3),
            },
        }
    }
    fn submit(request_id: crate::key_operation::KeyInteractionId) -> ProfileSetupWindowEvent {
        ProfileSetupEvent::PinCompleted {
            request_id,
            command: PinPromptCommand::Submit("1234".into()),
        }
        .into()
    }
    fn key(command: KeyOperationCommand) -> ProfileSetupWindowEvent {
        ProfileSetupWindowEvent::KeyOperation(command)
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Closing the wizard while editing a Device Key signature" {
                verify "discard the draft and cancel the running setup once" {
                    use ProfileSetupEvent as Input;
                    let mut state = running();
                    state.update(Input::SignatureSettingsRequested.into());
                    assert!(state.signature_draft().is_none());
                    state.update(ProfileSetupWindowEvent::DeviceConfigurationRequested);
                    state.update(Input::SignatureSettingsRequested.into());
                    state.update(Input::SignatureChoiceChanged(2).into());
                    assert_eq!(state.signature_draft().unwrap().selected(), Some(2));
                    assert!(matches!(state.update(Input::Dismissed.into()), Some(ProfileSetupWindowCommand::CancelOperation)));
                    assert!(state.signature_draft().is_none());
                    assert!(state.update(Input::SignatureSettingsApplied.into()).is_none());
                    assert!(state.is_closing());
                    assert_eq!(state.signature_algorithm(), SshSignatureAlgorithm::EcdsaSha2NistP256);
                }
            }
            case "Close waits for cleanup and does not leak into the next setup" {
                verify "defer closing until cleanup completes and clear the close intent before reuse" {
                    let mut state = running();
                    assert!(matches!(
                        state.update(ProfileSetupEvent::Dismissed.into()),
                        Some(ProfileSetupWindowCommand::CancelOperation)
                    ));
                    assert!(state.is_closing());
                    assert!(state.update(ProfileSetupEvent::Dismissed.into()).is_none());
                    state.update(pin(request_id(1)));
                    assert!(matches!(
                        state.update(key(KeyOperationCommand::CloseOperationStatus)),
                        Some(ProfileSetupWindowCommand::KeyOperation(
                            KeyOperationCommand::CloseOperationStatus
                        ))
                    ));
                    assert!(matches!(
                        state.interaction_presentation(),
                        Presentation::Cancelling
                    ));
                    assert!(state.update(submit(request_id(1))).is_none());
                    assert!(matches!(
                        state.update(finished()),
                        Some(ProfileSetupWindowCommand::OperationSettled { close_window: true })
                    ));
                    assert!(state.update(finished()).is_none());
                    assert!(!state.is_closing());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    assert!(matches!(
                        state.update(finished()),
                        Some(ProfileSetupWindowCommand::OperationSettled {
                            close_window: false
                        })
                    ));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Back cancels without closing and retains settings for retry" {
                verify "keep the window and its form data after a Back cancellation" {
                    let mut state = running();
                    assert!(state.can_go_back());
                    assert!(matches!(
                        state.update(ProfileSetupEvent::BackRequested.into()),
                        Some(ProfileSetupWindowCommand::CancelOperation)
                    ));
                    assert!(state.update(ProfileSetupEvent::BackRequested.into()).is_none());
                    assert!(!state.can_go_back());
                    assert!(state.update(ProfileSetupEvent::Dismissed.into()).is_none());
                    assert!(!state.is_closing());
                    state.update(pin(request_id(1)));
                    assert!(state.update(submit(request_id(1))).is_none());
                    assert!(matches!(
                        state.update(finished()),
                        Some(ProfileSetupWindowCommand::OperationSettled {
                            close_window: false
                        })
                    ));
                    assert_eq!(state.name(), "Work");
                    assert!(state.can_start());
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Stale and duplicate pin completions cannot answer the current request" {
                verify "accept only the current outstanding PIN ID and consume it on completion" {
                    let mut state = running();
                    state.update(pin(request_id(1)));
                    state.update(pin(request_id(2)));
                    assert!(state.update(submit(request_id(1))).is_none());
                    assert_eq!(state.pin_request_id(), Some(request_id(2)));
                    assert!(matches!(
                        state.update(submit(request_id(2))),
                        Some(ProfileSetupWindowCommand::RespondPin { request_id: actual, .. }) if actual == request_id(2)
                    ));
                    assert!(state.update(submit(request_id(2))).is_none());
                    assert!(!matches!(
                        state.interaction_presentation(),
                        Presentation::SecurityKeyPin { .. }
                    ));
                    state.update(finished());
                    state.update(pin(request_id(3)));
                    assert!(state.pin_request_id().is_none());
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Recovery certificate QR uses progress when public-key confirmation is skipped" {
                verify "the second QR describes certificate authorization rather than verification" {
                    let mut state = running();
                    if let ProfileSetupWindowState::Running { roaming_key, .. } = &mut state {
                        *roaming_key = RoamingKeyChoice::Existing;
                    }
                    state.update(ProfileSetupWindowEvent::Progressed(
                        ProfileSetupProgress::ProvisioningDeviceKey,
                    ));
                    state.update(key(KeyOperationCommand::PresentHybridQr {
                        prompt_id: interaction_id(2),
                        value: "FIDO:/certificate".into(),
                        context: None,
                        security_key_available: false,
                        presented: tokio::sync::oneshot::channel().0,
                        replace_active: false,
                        unavailable: None,
                    }));
                    assert_eq!(state.interaction_presentation().purpose(),
                        Some(&AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey));
                }
            }
            case "Qr acknowledgement follows the shared presentation and keeps pin visible" {
                async: tokio;
                timeout: std::time::Duration::from_secs(60);
                verify "acknowledge the QR dismissal while retaining the active PIN presentation" {
                    let mut state = running();
                    let (presented, shown) = tokio::sync::oneshot::channel();
                    let command = state.update(key(KeyOperationCommand::PresentHybridQr {
                        prompt_id: interaction_id(1),
                        value: "FIDO:/test".into(),
                        context: None,
                        security_key_available: true,
                        presented,
                        replace_active: false,
                        unavailable: None,
                    }));
                    assert!(matches!(
                        state.interaction_presentation(),
                        Presentation::HybridQr(_)
                    ));
                    let Some(ProfileSetupWindowCommand::Acknowledge(presented)) = command else {
                        panic!("QR acknowledgement");
                    };
                    presented.send(()).unwrap();
                    shown.await.unwrap();
                    assert!(
                        state
                            .update(ProfileSetupEvent::UseSecurityKeyRequested(OperationId::new(
                                9
                            )).into())
                            .is_none()
                    );
                    state.update(pin(request_id(1)));
                    state.update(key(KeyOperationCommand::UpdateHybridAvailability {
                        reason: HybridTransportUnavailableReason::BluetoothDisabled,
                    }));
                    assert!(matches!(
                        state.interaction_presentation(),
                        Presentation::SecurityKeyPin { .. }
                    ));
                    let (acknowledged, closed) = tokio::sync::oneshot::channel();
                    let Some(ProfileSetupWindowCommand::Acknowledge(acknowledged)) =
                        state.update(key(KeyOperationCommand::DismissHybridQr {
                            prompt_id: interaction_id(1),
                            acknowledged,
                        }))
                    else {
                        panic!("dismissal acknowledgement");
                    };
                    acknowledged.send(()).unwrap();
                    closed.await.unwrap();
                    assert!(matches!(
                        state.interaction_presentation(),
                        Presentation::SecurityKeyPin { .. }
                    ));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Usb selection is checked against the presented operation before emitting a command" {
                verify "dispatch a USB switch only for the operation ID from the current QR" {
                    let mut state = running();
                    let (presented, _) = tokio::sync::oneshot::channel();
                    state.update(key(KeyOperationCommand::PresentHybridQr {
                        prompt_id: interaction_id(1),
                        value: "FIDO:/test".into(),
                        context: None,
                        security_key_available: true,
                        presented,
                        replace_active: false,
                        unavailable: None,
                    }));
                    assert!(
                        state
                            .update(ProfileSetupEvent::UseSecurityKeyRequested(OperationId::new(2)).into())
                            .is_none()
                    );
                    assert!(matches!(
                        state.update(ProfileSetupEvent::UseSecurityKeyRequested(OperationId::new(1)).into()),
                        Some(ProfileSetupWindowCommand::UseUsb(operation)) if operation == OperationId::new(1)
                    ));
                    assert!(
                        state
                            .update(ProfileSetupEvent::UseSecurityKeyRequested(OperationId::new(1)).into())
                            .is_none()
                    );
                    state.update(ProfileSetupWindowEvent::Progressed(ProfileSetupProgress::ProvisioningDeviceKey));
                    assert!(
                        state
                            .update(ProfileSetupEvent::UseSecurityKeyRequested(OperationId::new(1)).into())
                            .is_none()
                    );
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Old qr usb selection cannot replace a pin prompt in the same operation" {
                verify "ignore a USB switch from a QR that was replaced by PIN entry" {
                    let mut state = running();
                    let (presented, _) = tokio::sync::oneshot::channel();
                    state.update(key(KeyOperationCommand::PresentHybridQr {
                        prompt_id: interaction_id(1),
                        value: "FIDO:/test".into(),
                        context: None,
                        security_key_available: true,
                        presented,
                        replace_active: false,
                        unavailable: None,
                    }));
                    state.update(pin(request_id(2)));
                    assert!(
                        state
                            .update(ProfileSetupEvent::UseSecurityKeyRequested(OperationId::new(1)).into())
                            .is_none()
                    );
                    assert_eq!(state.pin_request_id(), Some(request_id(2)));
                    assert!(matches!(
                        state.interaction_presentation(),
                        Presentation::SecurityKeyPin { .. }
                    ));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Progress and completion clear old authenticator input" {
                verify "invalidate pending authenticator input when the step advances or completes" {
                    let mut state = running();
                    state.update(pin(request_id(1)));
                    state.update(ProfileSetupWindowEvent::Progressed(ProfileSetupProgress::ProvisioningDeviceKey));
                    assert!(state.pin_request_id().is_none());
                    assert!(matches!(
                        state.interaction_presentation(),
                        Presentation::WaitingForAuthenticator { .. }
                    ));
                    assert!(state.update(submit(request_id(1))).is_none());
                    state.update(finished());
                    state.update(key(KeyOperationCommand::UpdateHybridAvailability {
                        reason: HybridTransportUnavailableReason::BluetoothDisabled,
                    }));
                    assert!(!state.is_running());
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWindowState::update" {
            case "Missing passkey retry restarts recovery and new passkey choice returns to the form" {
                verify "restart recovery directly on Retry and return to editing on Create New" {
                    let mut state = ProfileSetupWindowState::source_form();
                    state.update(ProfileSetupEvent::NameChanged("Work".into()).into());
                    state.update(ProfileSetupEvent::RoamingKeyChanged(RoamingKeyChoice::Existing).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    let missing = || {
                        ProfileSetupWindowEvent::Finished(Arc::new(Err(ProfileSetupFailure::PasskeyNotFound)))
                    };
                    state.update(missing());
                    assert!(matches!(
                        state.update(ProfileSetupEvent::PasskeyNotFoundChoiceConfirmed.into()),
                        Some(ProfileSetupWindowCommand::Start(ProfileSetupRequest {
                            roaming_key: RoamingKeySetup::RecoverPasskey { location: RoamingKeyLocation::SecurityKey, .. },
                            ..
                        }))
                    ));
                    state.update(missing());
                    state.update(ProfileSetupEvent::PasskeyNotFoundChoiceChanged(
                            crate::profile_setup_window::PasskeyNotFoundChoice::CreateNewPasskey,
                        )
                        .into());
                    assert!(
                        state
                            .update(ProfileSetupEvent::PasskeyNotFoundChoiceConfirmed.into())
                            .is_none()
                    );
                    assert_eq!(state.roaming_key(), RoamingKeyChoice::CreateNew);
                    assert_eq!(state.submit_label(), "Next");
                    assert!(matches!(
                        state.update(ProfileSetupEvent::SetupRequested.into()),
                        Some(ProfileSetupWindowCommand::Start(ProfileSetupRequest {
                            roaming_key: RoamingKeySetup::CreatePasskey { .. },
                            ..
                        }))
                    ));
                }
            }
        }
    }
}
