use super::authorize_signing_request;
use crate::application::{ApplicationError, ProfileStore};
use crate::execution::ExecutionScope;
use crate::model::{ProfileId, ProfileSshIdentityKind};
use crate::service::{PasskeyService, PivService, RoamingKeyService};
use keyringd_ssh_agent_protocol::SshAgentSignRequest;

pub(crate) struct SignWithRoamingKeyExecution<'a, F, P> {
    scope: ExecutionScope,
    roaming_key_service: &'a RoamingKeyService<F, P>,
    profiles: &'a ProfileStore,
}

impl<'a, F, P> SignWithRoamingKeyExecution<'a, F, P> {
    pub(crate) fn new(
        roaming_key_service: &'a RoamingKeyService<F, P>,
        profiles: &'a ProfileStore,
    ) -> Self {
        Self {
            scope: ExecutionScope::new("sign_with_roaming_key"),
            roaming_key_service,
            profiles,
        }
    }
}

impl<F, P> SignWithRoamingKeyExecution<'_, F, P>
where
    F: PasskeyService,
    P: PivService,
{
    pub(crate) async fn execute(
        self,
        profile_id: &ProfileId,
        request: &SshAgentSignRequest,
    ) -> Result<keyringd_ssh_agent_protocol::SshSignature, ApplicationError> {
        self.scope
            .run(self.execute_inner(profile_id, request))
            .await
    }

    async fn execute_inner(
        self,
        profile_id: &ProfileId,
        request: &SshAgentSignRequest,
    ) -> Result<keyringd_ssh_agent_protocol::SshSignature, ApplicationError> {
        self.roaming_key_service
            .run(|service| async move {
                let profile = authorize_signing_request(
                    self.profiles,
                    profile_id,
                    request,
                    &[ProfileSshIdentityKind::RoamingKey],
                )?;
                let mut fido_target = crate::execution::operation::FidoOperationTarget::Unselected;
                service
                    .sign(
                        profile.roaming_key(),
                        request.data(),
                        &mut fido_target,
                        false,
                    )
                    .await
            })
            .await
    }
}
