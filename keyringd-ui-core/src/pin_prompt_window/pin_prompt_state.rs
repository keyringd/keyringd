use super::{PinPromptCommand, PinPromptEvent, SecurityKeyPinPrompt};
use crate::ComponentModel;
use keyringd_fido::ctap::Pin;
use zeroize::Zeroize;

#[derive(Clone, PartialEq, Eq)]
pub struct PinPromptState {
    pin: String,
    confirmation: String,
    minimum_length: u64,
    new_pin: bool,
    piv: bool,
    management_digits: Option<usize>,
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
        Self {
            pin: String::new(),
            confirmation: String::new(),
            minimum_length,
            new_pin: false,
            piv: false,
            management_digits: None,
            completed: false,
        }
    }

    pub fn for_prompt(prompt: &SecurityKeyPinPrompt) -> Self {
        let mut state = Self::new(prompt.minimum_length().unwrap_or(4));
        state.new_pin = prompt.is_new();
        state.piv = matches!(prompt, SecurityKeyPinPrompt::NewPiv);
        if let SecurityKeyPinPrompt::Piv {
            management_digits, ..
        } = prompt
        {
            state.piv = true;
            state.management_digits = *management_digits;
        }
        state
    }

    pub fn pin(&self) -> &str {
        &self.pin
    }

    pub fn confirmation(&self) -> &str {
        &self.confirmation
    }

    pub fn requires_confirmation(&self) -> bool {
        self.new_pin
    }

    pub fn can_submit(&self) -> bool {
        !self.completed && self.validation().0
    }

    pub fn validation_message(&self) -> Option<&'static str> {
        self.validation().1
    }

    fn validation(&self) -> (bool, Option<&'static str>) {
        if let Some(n) = self.management_digits {
            let ok = self.pin.len() == n && self.pin.bytes().all(|b| b.is_ascii_hexdigit());
            return (
                ok,
                (!ok && !self.pin.is_empty())
                    .then_some("Enter the complete hexadecimal management key."),
            );
        }
        if self.piv && self.new_pin {
            if let Err(message) = keyringd_core::application::PivPrompt::validate_new_pin(&self.pin)
            {
                return (false, (!self.pin.is_empty()).then_some(message));
            }
            let matches = self.pin == self.confirmation;
            return (
                matches,
                (!matches && !self.confirmation.is_empty()).then_some("PINs do not match."),
            );
        }
        if self.piv {
            return (
                (1..=8).contains(&self.pin.len()),
                (self.pin.len() > 8).then_some("A PIV PIN can contain at most 8 bytes."),
            );
        }
        let valid = Pin::from_text_with_minimum(&self.pin, self.minimum_length).is_ok();
        let matches = !self.new_pin || self.confirmation == self.pin;
        let message = if self.new_pin && !self.confirmation.is_empty() && !matches {
            Some("PINs do not match.")
        } else if !self.pin.is_empty() && !valid {
            Some("The PIN does not meet the authenticator's length requirements.")
        } else {
            None
        };
        (valid && matches, message)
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
            case "PIV PIN and management key use different validation" {
                verify "count PIN bytes and require the complete hexadecimal key" {
                    let mut state=PinPromptState::for_prompt(&SecurityKeyPinPrompt::Piv{reason:String::new(),management_digits:None});
                    state.update(PinPromptEvent::PinChanged("12345678".into()));
                    assert!(state.can_submit());
                    state.update(PinPromptEvent::PinChanged("1234567é".into()));
                    assert!(!state.can_submit());
                    let mut state=PinPromptState::for_prompt(&SecurityKeyPinPrompt::Piv{reason:String::new(),management_digits:Some(64)});
                    for value in ["gg".repeat(32),"aa".repeat(31)] {
                        state.update(PinPromptEvent::PinChanged(value));
                        assert!(!state.can_submit());
                    }
                    state.update(PinPromptEvent::PinChanged("AB".repeat(32)));
                    assert!(state.can_submit());
                    assert!(!format!("{state:?}").contains("ABAB"));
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
