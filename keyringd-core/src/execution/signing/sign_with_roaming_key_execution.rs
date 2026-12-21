use super::authorize_signing_request;
use crate::application::{ApplicationError, ProfileStore};
use crate::execution::ExecutionScope;
use crate::model::{ProfileId, ProfileSshIdentityKind};
use crate::service::{PasskeyService, RoamingKeyServices};
use crate::signing::fido::PasskeyAssertionProvider;
use keyringd_ssh_agent_protocol::SshAgentSignRequest;

pub(crate) struct SignWithRoamingKeyExecution<'a, F> {
    scope: ExecutionScope,
    roaming_key_services: &'a RoamingKeyServices<F>,
    profiles: &'a ProfileStore,
}

impl<'a, F> SignWithRoamingKeyExecution<'a, F> {
    pub(crate) fn new(
        roaming_key_services: &'a RoamingKeyServices<F>,
        profiles: &'a ProfileStore,
    ) -> Self {
        Self {
            scope: ExecutionScope::new("sign_with_roaming_key"),
            roaming_key_services,
            profiles,
        }
    }
}

impl<F> SignWithRoamingKeyExecution<'_, F>
where
    F: PasskeyService,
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
        self.roaming_key_services
            .run(|passkey_service| async move {
                let profile = authorize_signing_request(
                    self.profiles,
                    profile_id,
                    request,
                    &[ProfileSshIdentityKind::RoamingKey],
                )?;
                let mut fido_target = crate::execution::operation::FidoOperationTarget::Unselected;
                crate::execution::util::sign_with_roaming_key(
                    &mut PasskeyAssertionProvider::new(passkey_service, &mut fido_target),
                    self.roaming_key_services.piv.as_ref(),
                    profile.roaming_key(),
                    request.data(),
                    false,
                )
                .await
            })
            .await
    }
}
