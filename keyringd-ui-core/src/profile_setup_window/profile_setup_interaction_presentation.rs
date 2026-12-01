use super::HybridPrompt;
use crate::key_operation::AuthenticatorPromptPurpose;
use crate::pin_prompt_window::SecurityKeyPinPrompt;
use crate::security_key_window::AuthenticatorPromptStage;
use crate::text;
use keyringd_fido::AuthenticatorTransport;
use keyringd_fido_client::InteractionId;
#[cfg(test)]
use keyringd_fido_client::OperationId;

/// A snapshot of the operation area, without access to the wizard's lifecycle.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ProfileSetupInteractionPresentation {
    #[default]
    Hidden,
    Preparing {
        status: &'static str,
    },
    WaitingForAuthenticator {
        purpose: Option<AuthenticatorPromptPurpose>,
        status: &'static str,
    },
    HybridQr(HybridPrompt),
    SecurityKeyPin {
        request_id: InteractionId,
        request: SecurityKeyPinPrompt,
        purpose: Option<AuthenticatorPromptPurpose>,
        status: &'static str,
    },
    AuthenticatorPrompt {
        transport: AuthenticatorTransport,
        stage: AuthenticatorPromptStage,
        purpose: Option<AuthenticatorPromptPurpose>,
        status: &'static str,
    },
    Cancelling,
}

impl ProfileSetupInteractionPresentation {
    pub fn is_hidden(&self) -> bool {
        matches!(self, Self::Hidden)
    }

    pub fn is_cancelling(&self) -> bool {
        matches!(self, Self::Cancelling)
    }

    pub fn is_security_key_pin(&self) -> bool {
        matches!(self, Self::SecurityKeyPin { .. })
    }

    pub fn pin_request_id(&self) -> Option<InteractionId> {
        match self {
            Self::SecurityKeyPin { request_id, .. } => Some(*request_id),
            _ => None,
        }
    }

    pub fn purpose(&self) -> Option<&AuthenticatorPromptPurpose> {
        match self {
            Self::WaitingForAuthenticator { purpose, .. }
            | Self::SecurityKeyPin { purpose, .. }
            | Self::AuthenticatorPrompt { purpose, .. } => purpose.as_ref(),
            Self::HybridQr(prompt) => Some(&prompt.context),
            Self::Hidden | Self::Preparing { .. } | Self::Cancelling => None,
        }
    }

    pub fn stage_title(&self) -> String {
        self.purpose()
            .map(crate::qr_prompt_window::heading)
            .unwrap_or(text::PROFILE_SETUP_PREPARING_NEXT)
            .into()
    }

    pub fn stage_description(&self) -> String {
        self.purpose()
            .map(crate::qr_prompt_window::description)
            .unwrap_or_else(|| self.status().into())
    }

    pub fn title(&self) -> String {
        match self {
            Self::HybridQr(prompt) => crate::qr_prompt_window::heading(&prompt.context).into(),
            Self::Cancelling => text::PROFILE_SETUP_CANCELLING.into(),
            Self::Preparing { .. } => text::PROFILE_SETUP_PREPARING_NEXT.into(),
            Self::WaitingForAuthenticator { .. } => text::PROFILE_SETUP_PREPARING.into(),
            _ => self.security_key_text().0.into(),
        }
    }

    pub fn description(&self) -> String {
        match self {
            Self::HybridQr(prompt) => crate::qr_prompt_window::description(&prompt.context),
            Self::Preparing { .. } | Self::Cancelling => self.status().into(),
            Self::WaitingForAuthenticator { .. } => text::PROFILE_SETUP_PREPARING_NEXT.into(),
            _ => self.security_key_text().1,
        }
    }

    pub fn pin_prompt(&self) -> Option<SecurityKeyPinPrompt> {
        let Self::SecurityKeyPin {
            request, purpose, ..
        } = self
        else {
            return None;
        };
        let mut prompt = request.clone();
        prompt.reason = crate::security_key_window::pin_instruction(request, purpose.as_ref());
        Some(prompt)
    }

    fn status(&self) -> &'static str {
        match self {
            Self::Preparing { status, .. }
            | Self::WaitingForAuthenticator { status, .. }
            | Self::SecurityKeyPin { status, .. }
            | Self::AuthenticatorPrompt { status, .. } => status,
            Self::Cancelling => text::PROFILE_SETUP_CANCELLING_DESCRIPTION,
            Self::Hidden | Self::HybridQr(_) => text::PROFILE_SETUP_PREPARING,
        }
    }

    fn security_key_text(&self) -> (&'static str, String) {
        use crate::security_key_window;
        match self {
            Self::SecurityKeyPin {
                request, purpose, ..
            } => security_key_window::pin(request, purpose.as_ref()),
            Self::AuthenticatorPrompt {
                transport,
                stage,
                purpose,
                ..
            } => security_key_window::waiting(transport, *stage, purpose.as_ref()),
            _ => (
                text::PROFILE_SETUP_PREPARING,
                text::PROFILE_SETUP_PREPARING_NEXT.to_owned(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin_presentation(
        request: &SecurityKeyPinPrompt,
        purpose: AuthenticatorPromptPurpose,
    ) -> ProfileSetupInteractionPresentation {
        ProfileSetupInteractionPresentation::SecurityKeyPin {
            request_id: InteractionId::new(OperationId::new(1), 1),
            request: request.clone(),
            purpose: Some(purpose),
            status: "",
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupInteractionPresentation::pin_prompt" {
            case "Pin prompt uses the setup step and preserves input constraints" {
                verify "render the setup-specific PIN reason with the authenticator's input constraints" {
                    let request = SecurityKeyPinPrompt {
                        reason: "Backend instruction".into(),
                        attempts_left: Some(2),
                        minimum_length: Some(6),
                        new_pin: false,
                    };
                    let creation = pin_presentation(
                        &request,
                        AuthenticatorPromptPurpose::CreatePasskey,
                    )
                    .pin_prompt()
                    .unwrap();
                    let authorization = pin_presentation(
                        &request,
                        AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey,
                    )
                    .pin_prompt()
                    .unwrap();
                    assert!(creation.reason.contains("create the Passkey"));
                    assert!(authorization.reason.contains("authorize this computer"));
                    for prompt in [creation, authorization] {
                        assert_eq!(prompt.attempts_left, request.attempts_left);
                        assert_eq!(prompt.minimum_length, request.minimum_length);
                        assert_eq!(prompt.new_pin, request.new_pin);
                    }
                }
            }
        }
    }
}
