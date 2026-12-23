use crate::InteractionId;

/// Request the existing PIV PIN, optionally warning about factory credentials.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PinInteraction {
    id: InteractionId,
    warn_about_factory_defaults: bool,
}

impl PinInteraction {
    pub const fn new(id: InteractionId, warn_about_factory_defaults: bool) -> Self {
        Self {
            id,
            warn_about_factory_defaults,
        }
    }

    pub const fn id(&self) -> InteractionId {
        self.id
    }

    pub const fn warn_about_factory_defaults(&self) -> bool {
        self.warn_about_factory_defaults
    }
}
