/// Why an authenticator prompt is shown, including its security-key selection policy.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AuthenticatorPromptPurpose {
    CreatePasskey,
    CreatePiv,
    ApproveWithPiv,
    AuthorizeWithNewPasskey,
    FindExistingPasskey,
    RecoverPasskeyPublicKey,
    AuthorizeWithExistingPasskey,
    DeviceKeyProtectionChange { profile_name: String },
    DeviceKeyReplacement { profile_name: String },
    AgentRequest,
}

impl AuthenticatorPromptPurpose {
    pub fn allows_security_key_choice(&self) -> bool {
        matches!(
            self,
            Self::CreatePasskey
                | Self::FindExistingPasskey
                | Self::DeviceKeyProtectionChange { .. }
                | Self::DeviceKeyReplacement { .. }
                | Self::AgentRequest
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    keyringd_testkit::scenario! {
        group "AuthenticatorPromptPurpose::allows_security_key_choice" {
            case "Independent operations allow transport selection but bound setup steps do not" {
                verify "offer a transport chooser only when setup has not bound a transport" {
                    for context in [
                        AuthenticatorPromptPurpose::CreatePasskey,
                        AuthenticatorPromptPurpose::FindExistingPasskey,
                        AuthenticatorPromptPurpose::DeviceKeyProtectionChange {
                            profile_name: "Work".into(),
                        },
                        AuthenticatorPromptPurpose::DeviceKeyReplacement {
                            profile_name: "Work".into(),
                        },
                        AuthenticatorPromptPurpose::AgentRequest,
                    ] {
                        assert!(context.allows_security_key_choice(), "{context:?}");
                    }
                    for context in [
                        AuthenticatorPromptPurpose::AuthorizeWithNewPasskey,
                        AuthenticatorPromptPurpose::RecoverPasskeyPublicKey,
                        AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey,
                    ] {
                        assert!(!context.allows_security_key_choice(), "{context:?}");
                    }
                }
            }
        }
    }
}
