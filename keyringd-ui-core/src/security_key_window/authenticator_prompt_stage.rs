use crate::key_operation::AuthenticatorPromptKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthenticatorPromptStage {
    Waiting,
    Prompt(AuthenticatorPromptKind),
    UserPresenceAfterPin,
}
