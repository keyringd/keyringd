use crate::{
    InteractionId, NewPinInteraction, NewPivPin, OperationId, PinInteraction, PivError,
    PivInteractionHandler, PivPin,
};

/// Shared across device probes for a single synchronous operation.
pub(crate) struct OperationContext<'a> {
    id: OperationId,
    sequence: u64,
    handler: &'a dyn PivInteractionHandler,
}

impl<'a> OperationContext<'a> {
    pub(crate) fn new(handler: &'a dyn PivInteractionHandler) -> Self {
        Self {
            id: OperationId::generate(),
            sequence: 0,
            handler,
        }
    }

    pub(crate) fn run<T>(
        handler: &'a dyn PivInteractionHandler,
        operation: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let mut context = Self::new(handler);
        context.id.span().in_scope(|| operation(&mut context))
    }

    fn next_interaction(&mut self) -> InteractionId {
        self.sequence += 1;
        InteractionId::new(self.id, self.sequence)
    }

    pub(crate) fn request_pin(
        &mut self,
        warn_about_factory_defaults: bool,
    ) -> Result<PivPin, PivError> {
        let id = self.next_interaction();
        id.span().in_scope(|| {
            self.handler
                .request_pin(PinInteraction::new(id, warn_about_factory_defaults))
        })
    }

    pub(crate) fn request_new_pin(&mut self) -> Result<NewPivPin, PivError> {
        let id = self.next_interaction();
        id.span()
            .in_scope(|| self.handler.request_new_pin(NewPinInteraction::new(id)))
    }
}
