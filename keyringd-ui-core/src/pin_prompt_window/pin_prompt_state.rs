use super::{PinPromptCommand, PinPromptEvent, SecurityKeyPinPrompt};
use crate::ComponentModel;
use keyringd_fido::ctap::Pin;
use zeroize::Zeroize;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PinMode {
    ExistingFido { minimum_length: u64 },
    NewFido { minimum_length: u64 },
    ExistingPiv,
    NewPiv,
}

#[derive(Clone, PartialEq, Eq)]
pub struct PinPromptState {
    pin: String,
    confirmation: String,
    mode: PinMode,
    completed: bool,
}

impl std::fmt::Debug for PinPromptState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PinPromptState([REDACTED])")
    }
}
impl Drop for PinPromptState {
    fn drop(&mut self) {
        self.pin.zeroize();
        self.confirmation.zeroize();
    }
}
impl Default for PinPromptState {
    fn default() -> Self {
        Self::new(4)
    }
}

impl PinPromptState {
    pub fn new(minimum_length: u64) -> Self {
        Self::with_mode(PinMode::ExistingFido { minimum_length })
    }

    fn with_mode(mode: PinMode) -> Self {
        Self {
            pin: String::new(),
            confirmation: String::new(),
            mode,
            completed: false,
        }
    }

    pub fn for_prompt(prompt: &SecurityKeyPinPrompt) -> Self {
        Self::with_mode(match prompt {
            SecurityKeyPinPrompt::NewPiv => PinMode::NewPiv,
            SecurityKeyPinPrompt::Piv { .. } => PinMode::ExistingPiv,
            SecurityKeyPinPrompt::Existing { .. } => PinMode::ExistingFido { minimum_length: 4 },
            SecurityKeyPinPrompt::New { minimum_length, .. } => PinMode::NewFido {
                minimum_length: *minimum_length,
            },
        })
    }

    pub fn pin(&self) -> &str {
        &self.pin
    }

    pub fn confirmation(&self) -> &str {
        &self.confirmation
    }

    pub fn requires_confirmation(&self) -> bool {
        matches!(self.mode, PinMode::NewPiv | PinMode::NewFido { .. })
    }

    pub fn can_submit(&self) -> bool {
        !self.completed && self.validation().0
    }

    pub fn validation_message(&self) -> Option<&'static str> {
        self.validation().1
    }

    fn validation(&self) -> (bool, Option<&'static str>) {
        let error = match self.mode {
            PinMode::NewPiv => {
                // The same value must work as both the PIN and PUK.
                if !(6..=8).contains(&self.pin.len())
                    || !self.pin.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
                {
                    Some("Use 6 to 8 printable ASCII characters.")
                } else if matches!(self.pin.as_str(), "123456" | "12345678") {
                    Some("Choose a PIN different from the default PIN and PUK.")
                } else {
                    None
                }
            }
            PinMode::ExistingPiv => (!(1..=8).contains(&self.pin.len()))
                .then_some("A PIV PIN can contain at most 8 bytes."),
            PinMode::NewFido { minimum_length } | PinMode::ExistingFido { minimum_length } => {
                Pin::from_text_with_minimum(&self.pin, minimum_length)
                    .is_err()
                    .then_some("The PIN does not meet the authenticator's length requirements.")
            }
        };
        if let Some(message) = error {
            return (false, (!self.pin.is_empty()).then_some(message));
        }
        let matches = !self.requires_confirmation() || self.confirmation == self.pin;
        let message = (!matches && !self.confirmation.is_empty()).then_some("PINs do not match.");
        (matches, message)
    }
}

impl ComponentModel for PinPromptState {
    type Event = PinPromptEvent;
    type Command = PinPromptCommand;

    fn update(&mut self, event: Self::Event) -> Option<Self::Command> {
        if self.completed {
            return None;
        }
        match event {
            PinPromptEvent::PinChanged(pin) => {
                self.pin.zeroize();
                self.pin = pin;
            }
            PinPromptEvent::ConfirmationChanged(confirmation) => {
                self.confirmation.zeroize();
                self.confirmation = confirmation;
            }
            PinPromptEvent::SubmitRequested if self.can_submit() => {
                self.completed = true;
                self.confirmation.zeroize();
                return Some(PinPromptCommand::Submit(std::mem::take(&mut self.pin)));
            }
            PinPromptEvent::CancelRequested => {
                self.completed = true;
                self.pin.zeroize();
                self.confirmation.zeroize();
                return Some(PinPromptCommand::Cancel);
            }
            PinPromptEvent::Dismissed => {
                self.completed = true;
                self.pin.zeroize();
                self.confirmation.zeroize();
                return Some(PinPromptCommand::Dismiss);
            }
            PinPromptEvent::SubmitRequested => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    keyringd_testkit::scenario! {
        group "PinPromptState::update" {
            case "Existing pin respects authenticator requirements and submits latest input" {
                verify "enable submit only for a valid PIN and send the most recent input" {
                    let mut state = PinPromptState::new(6);
                    for pin in ["", "12345", "123456\0"] {
                        state.update(PinPromptEvent::PinChanged(pin.into()));
                        assert!(!state.can_submit());
                        assert_eq!(state.update(PinPromptEvent::SubmitRequested), None);
                    }
                    state.update(PinPromptEvent::PinChanged("123456".into()));
                    assert!(state.can_submit());
                    assert_eq!(
                        state.update(PinPromptEvent::SubmitRequested),
                        Some(PinPromptCommand::Submit("123456".into()))
                    );
                    assert!(!state.can_submit());
                    assert_eq!(state.update(PinPromptEvent::SubmitRequested), None);
                    assert_eq!(state.update(PinPromptEvent::CancelRequested), None);
                    assert_eq!(state.update(PinPromptEvent::Dismissed), None);
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "PinPromptState::update" {
            case "PIV setup requires a confirmed new PIN" {
                verify "validate both shared credentials and never submit a default" {
                    let prompt = SecurityKeyPinPrompt::NewPiv;
                    assert_eq!(prompt.submit_label(), "Set Up PIV");
                    let mut state = PinPromptState::for_prompt(&prompt);
                    assert!(state.requires_confirmation());
                    for invalid in ["", "12345", "123456", "12345678", "123456789", "abcdeé", "a\nbcdef"] {
                        state.update(PinPromptEvent::PinChanged(invalid.into()));
                        state.update(PinPromptEvent::ConfirmationChanged(invalid.into()));
                        assert!(state.update(PinPromptEvent::SubmitRequested).is_none());
                    }
                    state.update(PinPromptEvent::PinChanged("234567".into()));
                    assert!(!state.can_submit());
                    state.update(PinPromptEvent::ConfirmationChanged("234567".into()));
                    assert!(matches!(state.update(PinPromptEvent::SubmitRequested), Some(PinPromptCommand::Submit(_))));
                }
            }
            case "PIV PIN length is measured in bytes" {
                verify "accept at most eight bytes" {
                    let mut state=PinPromptState::for_prompt(&SecurityKeyPinPrompt::Piv{reason:String::new()});
                    state.update(PinPromptEvent::PinChanged("12345678".into()));
                    assert!(state.can_submit());
                    state.update(PinPromptEvent::PinChanged("1234567é".into()));
                    assert!(!state.can_submit());
                    assert!(!format!("{state:?}").contains("1234567"));
                }
            }
            case "New pin cannot submit until confirmation matches the current pin" {
                verify "enable new PIN submission after both fields match" {
                    let mut state = PinPromptState::for_prompt(&SecurityKeyPinPrompt::New {
                        reason: String::new(),
                        minimum_length: 6,
                    });
                    assert!(state.requires_confirmation());
                    state.update(PinPromptEvent::PinChanged("123456".into()));
                    assert_eq!(state.update(PinPromptEvent::SubmitRequested), None);
                    state.update(PinPromptEvent::ConfirmationChanged("654321".into()));
                    assert!(state.validation_message().is_some());
                    assert!(!state.can_submit());
                    state.update(PinPromptEvent::ConfirmationChanged("123456".into()));
                    assert!(state.can_submit());
                    assert_eq!(state.validation_message(), None);
                    state.update(PinPromptEvent::PinChanged("654321".into()));
                    assert!(!state.can_submit());
                    state.update(PinPromptEvent::ConfirmationChanged("654321".into()));
                    assert_eq!(
                        state.update(PinPromptEvent::SubmitRequested),
                        Some(PinPromptCommand::Submit("654321".into()))
                    );
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "PinPromptState::update" {
            case "Cancellation and dismissal are terminal even with invalid input" {
                verify "consume cancel or dismiss once even when the PIN is invalid" {
                    for (event, command) in [
                        (PinPromptEvent::CancelRequested, PinPromptCommand::Cancel),
                        (PinPromptEvent::Dismissed, PinPromptCommand::Dismiss),
                    ] {
                        let mut state = PinPromptState::default();
                        state.update(PinPromptEvent::PinChanged("12".into()));
                        assert_eq!(state.update(event), Some(command));
                        state.update(PinPromptEvent::PinChanged("123456".into()));
                        assert!(state.pin().is_empty());
                        assert!(!state.can_submit());
                        assert_eq!(state.update(PinPromptEvent::Dismissed), None);
                    }
                }
            }
        }
    }
}
