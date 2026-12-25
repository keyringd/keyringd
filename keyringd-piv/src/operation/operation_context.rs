use crate::{
    InteractionId, NewPinInteraction, OperationId, PinInteraction, PivError, PivInteractionHandler,
    PivPin,
};
use tokio_util::sync::CancellationToken;

/// Tracks PIN interactions and cancellation for one PIV operation.
pub(crate) struct OperationContext<'a> {
    id: OperationId,
    sequence: u64,
    handler: &'a dyn PivInteractionHandler,
    cancellation: &'a CancellationToken,
}

impl<'a> OperationContext<'a> {
    pub(crate) fn new(
        handler: &'a dyn PivInteractionHandler,
        cancellation: &'a CancellationToken,
    ) -> Self {
        Self {
            id: OperationId::generate(),
            sequence: 0,
            handler,
            cancellation,
        }
    }

    pub(crate) fn run<T>(
        mut self,
        operation: impl FnOnce(&mut Self) -> Result<T, PivError>,
    ) -> Result<T, PivError> {
        self.check_cancellation()?;
        self.id.span().in_scope(|| operation(&mut self))
    }

    pub(crate) fn check_cancellation(&self) -> Result<(), PivError> {
        if self.cancellation.is_cancelled() {
            return Err(PivError::Cancelled);
        }
        Ok(())
    }

    pub(crate) fn request_pin(
        &mut self,
        warn_about_factory_defaults: bool,
    ) -> Result<PivPin, PivError> {
        self.prompt(|handler, id| {
            handler.request_pin(PinInteraction::new(id, warn_about_factory_defaults))
        })
    }

    pub(crate) fn request_new_pin(&mut self) -> Result<PivPin, PivError> {
        self.prompt(|handler, id| handler.request_new_pin(NewPinInteraction::new(id)))
    }

    fn prompt(
        &mut self,
        request: impl FnOnce(&dyn PivInteractionHandler, InteractionId) -> Result<PivPin, PivError>,
    ) -> Result<PivPin, PivError> {
        self.check_cancellation()?;
        self.sequence += 1;
        let id = InteractionId::new(self.id, self.sequence);
        let pin = id.span().in_scope(|| request(self.handler, id))?;
        self.check_cancellation()?;
        Ok(pin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct CancelOnInput(CancellationToken);

    impl PivInteractionHandler for CancelOnInput {
        fn request_pin(&self, _: PinInteraction) -> Result<PivPin, PivError> {
            self.0.cancel();
            Ok(PivPin::new("567891")?)
        }

        fn request_new_pin(&self, _: NewPinInteraction) -> Result<PivPin, PivError> {
            panic!("a cancelled operation must not prompt again")
        }
    }

    #[test]
    fn cancellation_during_input_discards_the_pin_and_prevents_another_prompt() {
        let cancellation = CancellationToken::new();
        let handler = CancelOnInput(cancellation.clone());
        let mut context = OperationContext::new(&handler, &cancellation);
        assert!(matches!(
            context.request_pin(false),
            Err(PivError::Cancelled)
        ));
        assert!(matches!(
            context.request_new_pin(),
            Err(PivError::Cancelled)
        ));
    }
}
