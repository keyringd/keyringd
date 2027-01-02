use super::AuthenticatorPromptPurpose;
use crate::text;
use keyringd_core::application::RoamingKeyChoice;

#[derive(Clone, Debug)]
/// User operation represented by one key-operation flow.
pub enum KeyOperationKind {
    ProfileSetup { roaming_key: RoamingKeyChoice },
    DeviceKeyProtectionChange { profile_name: String },
    DeviceKeyReplacement { profile_name: String },
    AgentRequest,
}

impl KeyOperationKind {
    pub(super) fn piv_pin_reason(&self, warn_about_factory_defaults: bool) -> String {
        let instruction = if warn_about_factory_defaults {
            text::PIN_PROMPT_PIV_FACTORY_WARNING
        } else {
            text::PIN_PROMPT_PIV_REASON
        };
        match self {
            Self::ProfileSetup { .. } => instruction.into(),
            Self::DeviceKeyReplacement { profile_name } => {
                format!("Approve the new Device Key for “{profile_name}”. {instruction}")
            }
            Self::DeviceKeyProtectionChange { profile_name } => {
                format!(
                    "Approve the Local authentication change for “{profile_name}”. {instruction}"
                )
            }
            Self::AgentRequest => format!("Approve this SSH request. {instruction}"),
        }
    }

    /// Profile setup derives its purpose from progress in the owning window.
    pub fn authenticator_prompt_purpose(&self) -> Option<AuthenticatorPromptPurpose> {
        Some(match self {
            Self::ProfileSetup { .. } => return None,
            Self::DeviceKeyProtectionChange { profile_name } => {
                AuthenticatorPromptPurpose::DeviceKeyProtectionChange {
                    profile_name: profile_name.clone(),
                }
            }
            Self::DeviceKeyReplacement { profile_name } => {
                AuthenticatorPromptPurpose::DeviceKeyReplacement {
                    profile_name: profile_name.clone(),
                }
            }
            Self::AgentRequest => AuthenticatorPromptPurpose::AgentRequest,
        })
    }
}
