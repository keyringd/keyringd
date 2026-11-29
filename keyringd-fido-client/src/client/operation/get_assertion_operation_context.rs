use super::operation_context::OperationContext;
use crate::FidoOperationTarget;
use crate::client::PreparedAssertion;

pub(crate) struct GetAssertionOperationContext<'a> {
    pub(crate) operation: OperationContext<'a>,
    pub(crate) prepared: &'a PreparedAssertion,
    pub(crate) target: FidoOperationTarget,
}

impl<'a> GetAssertionOperationContext<'a> {
    pub(crate) fn new(
        prepared: &'a PreparedAssertion,
        operation: OperationContext<'a>,
        target: FidoOperationTarget,
    ) -> Self {
        Self {
            operation,
            prepared,
            target,
        }
    }
}
