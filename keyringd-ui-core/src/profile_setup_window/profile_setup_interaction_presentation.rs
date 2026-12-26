use super::HybridPrompt;
use crate::key_operation::AuthenticatorPromptPurpose;
use crate::pin_prompt_window::SecurityKeyPinPrompt;
use crate::security_key_window::AuthenticatorPromptStage;
use crate::text;
use keyringd_fido::AuthenticatorTransport;
#[cfg(test)]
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
    WaitingForPiv {
        reason: keyringd_core::application::PivWaitReason,
        status: &'static str,
    },
    WaitingForAuthenticator {
        purpose: Option<AuthenticatorPromptPurpose>,
        status: &'static str,
    },
    HybridQr(HybridPrompt),
    SecurityKeyPin {
        request_id: crate::key_operation::KeyInteractionId,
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

    pub fn pin_request_id(&self) -> Option<crate::key_operation::KeyInteractionId> {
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
            Self::Hidden
            | Self::WaitingForPiv { .. }
            | Self::Preparing { .. }
            | Self::Cancelling => None,
        }
    }

    fn is_piv_pin(&self) -> bool {
        matches!(
            self,
            Self::SecurityKeyPin {
                request: SecurityKeyPinPrompt::NewPiv | SecurityKeyPinPrompt::Piv { .. },
                ..
            }
        )
    }

    pub fn stage_title(&self) -> String {
        if self.is_piv_pin() || matches!(self, Self::WaitingForPiv { .. }) {
            return self.title();
        }
        self.purpose()
            .map(crate::qr_prompt_window::heading)
            .unwrap_or(text::PROFILE_SETUP_PREPARING_NEXT)
            .into()
    }

    pub fn stage_description(&self) -> String {
        if self.is_piv_pin() {
            return String::new();
        }
        self.purpose()
            .map(crate::qr_prompt_window::description)
            .unwrap_or_else(|| self.status().into())
    }

    pub fn title(&self) -> String {
        match self {
            Self::HybridQr(prompt) => crate::qr_prompt_window::heading(&prompt.context).into(),
            Self::Cancelling => text::PROFILE_SETUP_CANCELLING.into(),
            Self::Preparing { .. } => text::PROFILE_SETUP_PREPARING_NEXT.into(),
            Self::WaitingForPiv { reason, .. } => super::labels::piv_wait_message(*reason).0.into(),
            Self::WaitingForAuthenticator { .. } => text::PROFILE_SETUP_PREPARING.into(),
            _ => self.security_key_text().0.into(),
        }
    }

    pub fn description(&self) -> String {
        match self {
            Self::HybridQr(prompt) => crate::qr_prompt_window::description(&prompt.context),
            Self::WaitingForPiv { .. } | Self::Preparing { .. } | Self::Cancelling => {
                self.status().into()
            }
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
        Some(
            request
                .clone()
                .with_reason(crate::security_key_window::pin_instruction(
                    request,
                    purpose.as_ref(),
                )),
        )
    }

    fn status(&self) -> &'static str {
        match self {
            Self::Preparing { status, .. }
            | Self::WaitingForPiv { status, .. }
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
            request_id: InteractionId::new(OperationId::new(1), 1).into(),
            request: request.clone(),
            purpose: Some(purpose),
            status: "",
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupInteractionPresentation::pin_prompt" {
            case "Pin prompt uses the setup step and preserves input constraints" {
                verify "keep the Passkey step visible while requesting a security key PIN" {
                    use AuthenticatorPromptPurpose::*;
                    let request = SecurityKeyPinPrompt::Existing {
                        reason: "Enter your PIN".into(),
                        attempts_left: Some(3),
                    };
                    for (purpose, heading) in [
                        (RecoverPasskeyPublicKey, "Verify Passkey"),
                        (AuthorizeWithNewPasskey, "Approve this computer"),
                        (AuthorizeWithExistingPasskey, "Approve this computer"),
                    ] {
                        let view = pin_presentation(&request, purpose);
                        assert_eq!(view.stage_title(), heading);
                        assert!(!view.stage_description().is_empty());
                    }
                }
                verify "use the PIV PIN action as the only wizard heading" {
                    let request = SecurityKeyPinPrompt::Piv { warn_about_factory_defaults: true };
                    let view = pin_presentation(&request, AuthenticatorPromptPurpose::CreatePiv);
                    assert_eq!(view.stage_title(), "Enter your PIV PIN");
                    assert!(view.stage_description().is_empty());
                    assert_eq!(view.pin_prompt().unwrap().reason(), crate::text::PIN_PROMPT_PIV_FACTORY_WARNING);
                }
                verify "render the setup-specific PIN reason with the authenticator's input constraints" {
                    let request = SecurityKeyPinPrompt::Existing {
                        reason: "Backend instruction".into(),
                        attempts_left: Some(2),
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
                    assert!(creation.reason().contains("create the Passkey"));
                    assert!(authorization.reason().contains("authorize this computer"));
                    for prompt in [creation, authorization] {
                        assert_eq!(prompt.attempts_left(), Some(2));
                        assert_eq!(prompt.minimum_length(), None);
                        assert!(!prompt.is_new());
                    }
                }
            }
        }
    }
}
