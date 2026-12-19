#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecurityKeyPinPrompt {
    Piv {
        reason: String,
        management_digits: Option<usize>,
    },
    Existing {
        reason: String,
        attempts_left: Option<u64>,
    },
    New {
        reason: String,
        minimum_length: u64,
    },
}

impl SecurityKeyPinPrompt {
    pub fn heading(&self) -> &'static str {
        match self {
            Self::Piv {
                management_digits: Some(_),
                ..
            } => "Enter your management key",
            Self::Piv { .. } => "Enter your PIV PIN",
            _ => super::pin_heading(self.is_new()),
        }
    }
    pub fn field_label(&self) -> &'static str {
        match self {
            Self::Piv {
                management_digits: Some(_),
                ..
            } => "Management key",
            _ => crate::text::PIN_PROMPT_PIN_LABEL,
        }
    }
    pub(crate) fn with_reason(self, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        match self {
            Self::Piv { .. } => self,
            Self::Existing { attempts_left, .. } => Self::Existing {
                reason,
                attempts_left,
            },
            Self::New { minimum_length, .. } => Self::New {
                reason,
                minimum_length,
            },
        }
    }

    pub fn reason(&self) -> &str {
        match self {
            Self::Piv { reason, .. } | Self::Existing { reason, .. } | Self::New { reason, .. } => {
                reason
            }
        }
    }

    pub fn attempts_left(&self) -> Option<u64> {
        match self {
            Self::Existing { attempts_left, .. } => *attempts_left,
            Self::Piv { .. } | Self::New { .. } => None,
        }
    }

    pub fn minimum_length(&self) -> Option<u64> {
        match self {
            Self::New { minimum_length, .. } => Some(*minimum_length),
            Self::Piv { .. } | Self::Existing { .. } => None,
        }
    }

    pub fn is_new(&self) -> bool {
        matches!(self, Self::New { .. })
    }
}
