use super::AuthenticatorPromptStage;
use crate::key_operation::AuthenticatorPromptKind;
use crate::key_operation::AuthenticatorPromptPurpose;
use crate::pin_prompt_window::SecurityKeyPinPrompt;
use crate::text;

pub fn operation_prompt_text(
    operation: &crate::key_operation::KeyOperationKind,
    prompt_kind: AuthenticatorPromptKind,
    retry: bool,
) -> (&'static str, String) {
    use crate::key_operation::KeyOperationKind;
    let title = match prompt_kind {
        AuthenticatorPromptKind::AuthenticatorSelection => text::SECURITY_KEY_SELECTION_HEADING,
        AuthenticatorPromptKind::BuiltInUserVerification => text::SECURITY_KEY_VERIFICATION_HEADING,
        AuthenticatorPromptKind::UserPresence if retry => text::SECURITY_KEY_RETRY_HEADING,
        AuthenticatorPromptKind::UserPresence => text::SECURITY_KEY_APPROVAL_HEADING,
    };
    if prompt_kind == AuthenticatorPromptKind::AuthenticatorSelection {
        return (title, text::SECURITY_KEY_SELECTION_DESCRIPTION.into());
    }
    let action = match operation {
        KeyOperationKind::DeviceKeyProtectionChange { profile_name } => {
            format!("authorize the Local authentication change for “{profile_name}”")
        }
        KeyOperationKind::DeviceKeyReplacement { profile_name } => {
            format!("authorize the new Device Key for “{profile_name}”")
        }
        KeyOperationKind::ProfileSetup { .. } => text::SECURITY_KEY_SETUP_ACTION.into(),
        KeyOperationKind::AgentRequest => text::SECURITY_KEY_SSH_ACTION.into(),
    };
    let explanation = if prompt_kind == AuthenticatorPromptKind::BuiltInUserVerification {
        format!(
            "Verify your identity on your security key to {action}. Use its built-in verification, such as its fingerprint sensor."
        )
    } else if retry {
        format!("The key did not respond in time. Touch it again to {action}.")
    } else {
        format!("Touch your security key to {action}.")
    };
    (title, explanation)
}

pub fn pin(
    request: &SecurityKeyPinPrompt,
    context: Option<&AuthenticatorPromptPurpose>,
) -> (&'static str, String) {
    let explanation = crate::pin_prompt_window::pin_explanation(
        &pin_instruction(request, context),
        request.minimum_length(),
        request.attempts_left(),
    );
    (request.heading(), explanation)
}

fn pin_instruction(
    request: &SecurityKeyPinPrompt,
    context: Option<&AuthenticatorPromptPurpose>,
) -> String {
    if matches!(request, SecurityKeyPinPrompt::Piv { .. }) {
        let purpose = match context {
            Some(AuthenticatorPromptPurpose::CreatePiv) => text::PIN_PROMPT_CREATE_PIV,
            Some(AuthenticatorPromptPurpose::ApproveWithPiv) => text::PIN_PROMPT_APPROVE_PIV,
            _ => return request.reason().to_owned(),
        };
        return format!("{purpose} {}", request.reason());
    }
    if request.is_new() {
        request.reason().to_owned()
    } else {
        match context {
            Some(AuthenticatorPromptPurpose::CreatePasskey) => text::SECURITY_KEY_CREATE_PIN,
            Some(AuthenticatorPromptPurpose::AuthorizeWithNewPasskey) => {
                text::SECURITY_KEY_AUTHORIZE_NEW_PIN
            }
            Some(AuthenticatorPromptPurpose::FindExistingPasskey) => text::SECURITY_KEY_FIND_PIN,
            Some(AuthenticatorPromptPurpose::RecoverPasskeyPublicKey) => {
                text::SECURITY_KEY_VERIFY_PIN
            }
            Some(AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey) => {
                text::SECURITY_KEY_AUTHORIZE_EXISTING_PIN
            }
            _ => request.reason(),
        }
        .to_owned()
    }
}

pub fn waiting(
    transport: &keyringd_fido::AuthenticatorTransport,
    stage: AuthenticatorPromptStage,
    context: Option<&AuthenticatorPromptPurpose>,
) -> (&'static str, String) {
    let (title, explanation) = match transport.as_str() {
        "usb" => match stage {
            AuthenticatorPromptStage::Prompt(AuthenticatorPromptKind::BuiltInUserVerification) => (
                text::SECURITY_KEY_VERIFICATION_HEADING,
                security_key_uv_instruction(context),
            ),
            AuthenticatorPromptStage::Prompt(AuthenticatorPromptKind::AuthenticatorSelection) => (
                text::SECURITY_KEY_SELECTION_HEADING,
                text::SECURITY_KEY_SELECTION_DESCRIPTION.to_owned(),
            ),
            AuthenticatorPromptStage::Prompt(AuthenticatorPromptKind::UserPresence) => (
                approval_title(context),
                security_key_touch_instruction(context, false),
            ),
            AuthenticatorPromptStage::UserPresenceAfterPin => (
                approval_title(context),
                security_key_touch_instruction(context, true),
            ),
            AuthenticatorPromptStage::Waiting => (
                text::SECURITY_KEY_DEFAULT_HEADING,
                text::SECURITY_KEY_DEFAULT_DESCRIPTION.to_owned(),
            ),
        },
        "hybrid" => (
            text::AUTHENTICATOR_PHONE_HEADING,
            text::AUTHENTICATOR_PHONE_DESCRIPTION.to_owned(),
        ),
        _ => (
            text::PROFILE_SETUP_CONFIRM_OPERATION,
            text::AUTHENTICATOR_DEFAULT_DESCRIPTION.to_owned(),
        ),
    };
    (title, explanation)
}

fn approval_title(context: Option<&AuthenticatorPromptPurpose>) -> &'static str {
    match context {
        Some(
            AuthenticatorPromptPurpose::ApproveWithPiv | AuthenticatorPromptPurpose::CreatePiv,
        ) => text::SECURITY_KEY_PIV_TOUCH_HEADING,
        Some(AuthenticatorPromptPurpose::CreatePasskey) => text::SECURITY_KEY_CREATE_HEADING,
        Some(
            AuthenticatorPromptPurpose::AuthorizeWithNewPasskey
            | AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey,
        ) => text::SECURITY_KEY_AUTHORIZE_HEADING,
        Some(AuthenticatorPromptPurpose::FindExistingPasskey) => text::SECURITY_KEY_FIND_HEADING,
        Some(AuthenticatorPromptPurpose::RecoverPasskeyPublicKey) => {
            text::SECURITY_KEY_VERIFY_HEADING
        }
        _ => text::SECURITY_KEY_APPROVAL_HEADING,
    }
}
fn security_key_touch_instruction(
    context: Option<&AuthenticatorPromptPurpose>,
    after_pin: bool,
) -> String {
    let instruction = match context {
        Some(
            AuthenticatorPromptPurpose::ApproveWithPiv | AuthenticatorPromptPurpose::CreatePiv,
        ) => return text::SECURITY_KEY_PIV_TOUCH_DESCRIPTION.into(),
        Some(AuthenticatorPromptPurpose::CreatePasskey) => text::SECURITY_KEY_CREATE_TOUCH,
        Some(AuthenticatorPromptPurpose::AuthorizeWithNewPasskey) => {
            text::SECURITY_KEY_AUTHORIZE_NEW_TOUCH
        }
        Some(AuthenticatorPromptPurpose::FindExistingPasskey) => text::SECURITY_KEY_FIND_TOUCH,
        Some(AuthenticatorPromptPurpose::RecoverPasskeyPublicKey) => {
            text::SECURITY_KEY_VERIFY_TOUCH
        }
        Some(AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey) => {
            text::SECURITY_KEY_AUTHORIZE_EXISTING_TOUCH
        }
        _ => text::SECURITY_KEY_DEFAULT_TOUCH,
    };
    if after_pin {
        format!("The PIN was accepted. {instruction}")
    } else {
        instruction.to_owned()
    }
}

fn security_key_uv_instruction(context: Option<&AuthenticatorPromptPurpose>) -> String {
    let instruction = match context {
        Some(AuthenticatorPromptPurpose::CreatePasskey) => text::SECURITY_KEY_CREATE_VERIFICATION,
        Some(AuthenticatorPromptPurpose::AuthorizeWithNewPasskey) => {
            text::SECURITY_KEY_AUTHORIZE_NEW_VERIFICATION
        }
        Some(AuthenticatorPromptPurpose::FindExistingPasskey) => {
            text::SECURITY_KEY_FIND_VERIFICATION
        }
        Some(AuthenticatorPromptPurpose::RecoverPasskeyPublicKey) => {
            text::SECURITY_KEY_VERIFY_VERIFICATION
        }
        Some(AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey) => {
            text::SECURITY_KEY_AUTHORIZE_EXISTING_VERIFICATION
        }
        _ => text::SECURITY_KEY_DEFAULT_VERIFICATION,
    };
    format!("{instruction} Use its built-in verification, such as its fingerprint sensor.")
}

#[cfg(test)]
mod tests {
    use super::*;

    keyringd_testkit::scenario! {
        group "operation_prompt_text" {
            case "Presence copy keeps protection change distinct from replacement and preserves retry" {
                verify "render operation-specific security-key text and retain the retry guidance" {
                    use crate::key_operation::KeyOperationKind;
                    let (_, protection) = operation_prompt_text(
                        &KeyOperationKind::DeviceKeyProtectionChange {
                            profile_name: "Work".into(),
                        },
                        AuthenticatorPromptKind::UserPresence,
                        false,
                    );
                    assert!(protection.contains("Local authentication change for “Work”"));
                    assert!(!protection.contains("replacement"));
                    let (retry_title, retry_explanation) = operation_prompt_text(
                        &KeyOperationKind::AgentRequest,
                        AuthenticatorPromptKind::UserPresence,
                        true,
                    );
                    assert!(retry_title.contains("again"));
                    assert!(retry_explanation.contains("did not respond in time"));
                    let (_, uv) = operation_prompt_text(
                        &KeyOperationKind::AgentRequest,
                        AuthenticatorPromptKind::BuiltInUserVerification,
                        false,
                    );
                    assert!(uv.contains("fingerprint sensor"));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "pin" {
            case "Pin copy reflects the requested PIN interaction" {
                verify "show attempts only for an existing PIN and minimum length only for a new PIN" {
                    let existing = SecurityKeyPinPrompt::Existing {
                        reason: "Enter PIN".into(),
                        attempts_left: Some(2),
                    };
                    let (_, existing_explanation) = pin(
                        &existing,
                        Some(&AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey),
                    );
                    assert!(existing_explanation.contains("one last time"));
                    assert!(existing_explanation.contains("2 attempts remaining"));
                    assert!(!existing_explanation.contains("at least"));

                    let new = SecurityKeyPinPrompt::New {
                        reason: "Choose a PIN".into(),
                        minimum_length: 6,
                    };
                    let (_, new_explanation) = pin(&new, None);
                    assert!(new_explanation.contains("at least 6 characters"));
                    assert!(!new_explanation.contains("attempts remaining"));
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "security_key_touch_instruction" {
            case "Repeated security key touches explain the sequence" {
                verify "give different instructions for selecting the key and approving the request" {
                    assert!(
                        security_key_touch_instruction(
                            Some(&AuthenticatorPromptPurpose::AuthorizeWithNewPasskey),
                            false,
                        )
                        .contains("again")
                    );
                    assert!(
                        security_key_touch_instruction(
                            Some(&AuthenticatorPromptPurpose::AuthorizeWithExistingPasskey),
                            true,
                        )
                        .contains("one last time")
                    );
                }
            }
        }
    }
}
