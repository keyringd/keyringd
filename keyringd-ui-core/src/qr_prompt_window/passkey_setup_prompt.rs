use crate::text;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PasskeySetupPrompt {
    Create,
    Find,
    RecoverPublicKey,
    AuthorizeNew,
    AuthorizeExisting,
}

impl PasskeySetupPrompt {
    pub fn for_purpose(context: &crate::key_operation::AuthenticatorPromptPurpose) -> Option<Self> {
        use crate::key_operation::AuthenticatorPromptPurpose;
        match context {
            AuthenticatorPromptPurpose::CreatePasskey => Some(Self::Create),
            AuthenticatorPromptPurpose::FindExistingPasskey => Some(Self::Find),
            AuthenticatorPromptPurpose::RecoverPasskeyPublicKey => Some(Self::RecoverPublicKey),
            AuthenticatorPromptPurpose::AuthorizeWithNewPasskey => Some(Self::AuthorizeNew),
            AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey => {
                Some(Self::AuthorizeExisting)
            }
            _ => None,
        }
    }

    pub fn heading(self) -> &'static str {
        match self {
            Self::Create => text::PROFILE_SETUP_CREATE_HEADING,
            Self::Find => text::PROFILE_SETUP_FIND_HEADING,
            Self::RecoverPublicKey => text::PROFILE_SETUP_RECOVER_PUBLIC_KEY_HEADING,
            Self::AuthorizeNew => text::PROFILE_SETUP_AUTHORIZE_NEW_HEADING,
            Self::AuthorizeExisting => text::PROFILE_SETUP_AUTHORIZE_EXISTING_HEADING,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Create => text::PROFILE_SETUP_CREATE_DESCRIPTION,
            Self::Find => text::PROFILE_SETUP_FIND_DESCRIPTION,
            Self::RecoverPublicKey => text::PROFILE_SETUP_RECOVER_PUBLIC_KEY_DESCRIPTION,
            Self::AuthorizeNew => text::PROFILE_SETUP_AUTHORIZE_NEW_DESCRIPTION,
            Self::AuthorizeExisting => text::PROFILE_SETUP_AUTHORIZE_DESCRIPTION,
        }
    }
    pub fn scan_instruction(self) -> &'static str {
        match self {
            Self::Create => text::PROFILE_SETUP_CREATE_SCAN,
            Self::Find => text::PROFILE_SETUP_FIND_SCAN,
            Self::RecoverPublicKey => text::PROFILE_SETUP_RECOVER_PUBLIC_KEY_SCAN,
            Self::AuthorizeNew => text::PROFILE_SETUP_AUTHORIZE_NEW_SCAN,
            Self::AuthorizeExisting => text::PROFILE_SETUP_AUTHORIZE_EXISTING_SCAN,
        }
    }
}
