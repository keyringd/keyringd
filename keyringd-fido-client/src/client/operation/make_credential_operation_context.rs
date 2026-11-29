use super::operation_context::OperationContext;
use crate::FidoOperationTarget;
use crate::client::PreparedMakeCredential;

pub(crate) struct MakeCredentialOperationContext<'a> {
    pub(crate) operation: OperationContext<'a>,
    pub(crate) prepared: &'a PreparedMakeCredential,
    pub(crate) target: FidoOperationTarget,
}

impl<'a> MakeCredentialOperationContext<'a> {
    pub(crate) fn new(
        prepared: &'a PreparedMakeCredential,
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
