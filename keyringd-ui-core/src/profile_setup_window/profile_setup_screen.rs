#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileSetupScreen {
    Form,
    PasskeyNotFound,
    RoamingKeySelection,
    Interaction,
    Completed,
    Cancelling,
}
