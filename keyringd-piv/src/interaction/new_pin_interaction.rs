use crate::InteractionId;

/// Request consent and a new PIN for shared PIV credentials.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NewPinInteraction {
    id: InteractionId,
}

impl NewPinInteraction {
    pub const fn new(id: InteractionId) -> Self {
        Self { id }
    }

    pub const fn id(&self) -> InteractionId {
        self.id
    }
}
