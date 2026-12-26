use crate::text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecurityKeyPinPrompt {
    NewPiv,
    Piv {
        warn_about_factory_defaults: bool,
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
    pub fn submit_label(&self) -> &'static str {
        match self {
            Self::NewPiv => text::PIN_PROMPT_SETUP_PIV,
            _ => text::CONTINUE,
        }
    }

    pub fn heading(&self) -> &'static str {
        match self {
            Self::NewPiv => text::PIN_PROMPT_NEW_PIV_HEADING,
            Self::Piv { .. } => text::PIN_PROMPT_PIV_HEADING,
            _ => super::pin_heading(self.is_new()),
        }
    }
    pub fn field_label(&self) -> &'static str {
        match self {
            Self::NewPiv => text::PIN_PROMPT_NEW_PIV_LABEL,
            _ => text::PIN_PROMPT_PIN_LABEL,
        }
    }
    pub(crate) fn with_reason(self, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        match self {
            Self::Piv { .. } | Self::NewPiv => self,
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
            Self::NewPiv => text::PIN_PROMPT_NEW_PIV_REASON,
            Self::Piv {
                warn_about_factory_defaults: true,
            } => text::PIN_PROMPT_PIV_FACTORY_WARNING,
            Self::Piv {
                warn_about_factory_defaults: false,
            } => text::PIN_PROMPT_PIV_REASON,
            Self::Existing { reason, .. } | Self::New { reason, .. } => reason,
        }
    }

    pub fn attempts_left(&self) -> Option<u64> {
        match self {
            Self::Existing { attempts_left, .. } => *attempts_left,
            Self::NewPiv | Self::Piv { .. } | Self::New { .. } => None,
        }
    }

    pub fn minimum_length(&self) -> Option<u64> {
        match self {
            Self::New { minimum_length, .. } => Some(*minimum_length),
            Self::NewPiv | Self::Piv { .. } | Self::Existing { .. } => None,
        }
    }

    pub fn is_new(&self) -> bool {
        matches!(self, Self::NewPiv | Self::New { .. })
    }
}
