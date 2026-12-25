use super::DeviceKeyConfiguredProfileDraft;
use super::DeviceKeyReadyProfileDraft;
use super::ProfileDraft;
use super::RoamingKeyReadyProfileDraft;
use crate::application::ProfileSetupRequest;
use crate::application::{ApplicationError, OperationRejectionReason, ProfileStore};
use crate::application::{
    ProfileSetupFailure, ProfileSetupInteractionHandler, ProfileSetupProgress, RoamingKeyChoice,
    RoamingKeySetup,
};
use crate::execution::ExecutionScope;
use crate::execution::operation::FidoOperationTarget;
use crate::execution::util::DeviceKeyCertificateIssuer;
use crate::execution::util::delete_key_best_effort;
use crate::model::Profile;
use crate::model::ProfileId;
use crate::model::device_key::DeviceKey;
use crate::model::roaming_key::Challenge;
use crate::model::roaming_key::CredentialId;
use crate::model::roaming_key::Passkey;
use crate::model::roaming_key::PasskeyAttestationResponse;
use crate::model::roaming_key::RoamingKey;
use crate::service::DeviceKeyGenerationReason;
use crate::service::DeviceKeyGenerationRequest;
use crate::service::DeviceKeyMaterial;
use crate::service::PivDeviceAvailability;
use crate::service::{DeviceKeyService, PasskeyService, PivService, RoamingKeyService};
use crate::signing::fido::{
    PasskeyAssertionProvider, passkey_assertion_options, remember_passkey_target,
};
use crate::util::crypto;
use keyringd_fido::webauthn::AuthenticationExtensionsClientInputs;
use keyringd_fido::webauthn::LargeBlobOutput;
use keyringd_fido::webauthn::{
    AuthenticatorSelectionCriteria, CredentialProtectionPolicy, LargeBlobInput, LargeBlobSupport,
    PublicKeyCredentialCreationOptions, PublicKeyCredentialParameters, PublicKeyCredentialRpEntity,
    PublicKeyCredentialType, PublicKeyCredentialUserEntity,
};
use keyringd_fido::{CollectedClientData, ResidentKeyRequirement, UserVerificationRequirement};
use keyringd_fido_client::{AssertionResponse, ClientData, GetAssertionResult};
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;
use tokio_util::sync::CancellationToken;

/// Completes one profile registration, including Roaming Key selection and cleanup of uncommitted keys.
pub(crate) struct SetupProfileExecution<'a, D: DeviceKeyService, F, P> {
    scope: ExecutionScope,
    device_key_service: &'a D,
    roaming_key_service: &'a RoamingKeyService<F, P>,
    profiles: &'a ProfileStore,
}

impl<'a, D: DeviceKeyService, F, P> SetupProfileExecution<'a, D, F, P> {
    pub(crate) fn new(
        device_key_service: &'a D,
        roaming_key_service: &'a RoamingKeyService<F, P>,
        profiles: &'a ProfileStore,
    ) -> Self {
        Self {
            scope: ExecutionScope::new("setup_profile"),
            device_key_service,
            roaming_key_service,
            profiles,
        }
    }
}

impl<D: DeviceKeyService, F: PasskeyService, P: PivService> SetupProfileExecution<'_, D, F, P> {
    pub(crate) async fn execute(
        self,
        context: &D::OperationContext,
        cancellation: &CancellationToken,
        request: ProfileSetupRequest,
        interaction: impl ProfileSetupInteractionHandler,
    ) -> Result<Profile, ProfileSetupFailure> {
        self.scope
            .run(self.execute_inner(context, cancellation, request, interaction))
            .await
            .map_err(ProfileSetupFailure::from)
    }

    async fn execute_inner(
        &self,
        context: &D::OperationContext,
        cancellation: &CancellationToken,
        request: ProfileSetupRequest,
        mut interaction: impl ProfileSetupInteractionHandler,
    ) -> Result<Profile, ApplicationError> {
        interaction.report_progress(ProfileSetupProgress::Starting);
        Self::check_cancellation(cancellation)?;
        let name = request.display_name.trim();
        Profile::validate_display_name(name)
            .map_err(|_| OperationRejectionReason::InvalidProfileName)?;
        let mut fido_target = FidoOperationTarget::Unselected;
        let choice = request.roaming_key.choice();
        let roaming_key_ready = match request.roaming_key {
            RoamingKeySetup::CreatePasskey {
                location,
                signature_algorithm,
            }
            | RoamingKeySetup::RecoverPasskey {
                location,
                signature_algorithm,
            } => {
                Passkey::curve_for_signature_algorithm(&signature_algorithm).map_err(|_| {
                    OperationRejectionReason::UnsupportedRoamingKeySignatureAlgorithm
                })?;
                let draft =
                    ProfileDraft::new(ProfileId::new(), name.to_owned(), signature_algorithm);
                fido_target = location.passkey_target();
                match choice {
                    RoamingKeyChoice::CreateNew => {
                        interaction.report_progress(ProfileSetupProgress::CreatingPasskey);
                        Self::check_cancellation(cancellation)?;
                        self.create_passkey(cancellation, &mut fido_target, draft)
                            .await?
                    }
                    RoamingKeyChoice::Existing => {
                        self.recover_passkey(
                            &mut fido_target,
                            draft,
                            cancellation,
                            &mut interaction,
                        )
                        .await?
                    }
                }
            }
            RoamingKeySetup::CreatePiv { algorithm } => {
                let key = self
                    .create_piv(algorithm, cancellation, &mut interaction)
                    .await?;
                ProfileDraft::new(ProfileId::new(), name.to_owned(), key.signature_algorithm())
                    .with_roaming_key(RoamingKey::Piv(key))
            }
            RoamingKeySetup::RecoverPiv => {
                let key = self.recover_piv(cancellation, &mut interaction).await?;
                ProfileDraft::new(ProfileId::new(), name.to_owned(), key.signature_algorithm())
                    .with_roaming_key(RoamingKey::Piv(key))
            }
        };
        Self::check_cancellation(cancellation)?;
        let config = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(ApplicationError::OperationCanceled),
            result = interaction.configure_device_key() => result?,
        };
        Self::check_cancellation(cancellation)?;
        self.provision_and_commit_profile(
            context,
            cancellation,
            &mut fido_target,
            roaming_key_ready.with_device_key_config(config)?,
            choice,
            |step| interaction.report_progress(step),
        )
        .await
    }

    async fn create_piv(
        &self,
        algorithm: keyringd_piv::PivKeyAlgorithm,
        cancellation: &CancellationToken,
        interaction: &mut impl ProfileSetupInteractionHandler,
    ) -> Result<crate::model::roaming_key::PivKey, ApplicationError> {
        let mut previous = None;
        let serial = loop {
            Self::check_cancellation(cancellation)?;
            let device = self
                .roaming_key_service
                .run_with_cancellable_wait(cancellation, |service| async {
                    service
                        .piv()
                        .find_creation_device()
                        .await
                        .map_err(ApplicationError::from)
                })
                .await?;
            Self::check_cancellation(cancellation)?;
            let reason = match device {
                PivDeviceAvailability::Ready { serial } => break serial,
                PivDeviceAvailability::Waiting(reason) => reason,
            };
            let progress = ProfileSetupProgress::WaitingForPiv { reason };
            if previous != Some(progress) {
                interaction.report_progress(progress);
                previous = Some(progress);
            }
            tokio::select! {
                _ = cancellation.cancelled() => return Err(ApplicationError::OperationCanceled),
                _ = tokio::time::sleep(std::time::Duration::from_millis(750)) => {}
            }
        };
        interaction.report_progress(ProfileSetupProgress::CreatingPiv);
        let key = self
            .roaming_key_service
            .run_with_cancellable_wait(cancellation, |service| async {
                service
                    .piv()
                    .create_key(serial, algorithm, cancellation)
                    .await
                    .map_err(ApplicationError::from)
            })
            .await?;
        if key.algorithm() != algorithm {
            return Err(ApplicationError::InvariantViolation(
                "unexpected PIV key algorithm".into(),
            ));
        }
        Ok(key.into())
    }

    async fn recover_piv(
        &self,
        cancellation: &CancellationToken,
        interaction: &mut impl ProfileSetupInteractionHandler,
    ) -> Result<crate::model::roaming_key::PivKey, ApplicationError> {
        let keys = self
            .roaming_key_service
            .run_with_cancellable_wait(cancellation, |service| async {
                service
                    .piv()
                    .list_keys()
                    .await
                    .map_err(ApplicationError::from)
            })
            .await?;
        Self::check_cancellation(cancellation)?;
        if keys.is_empty() {
            return Err(keyringd_piv::PivError::KeyNotFound.into());
        }
        let labels = keys
            .iter()
            .map(|(_, created_at)| Self::roaming_key_display_name(*created_at))
            .collect();
        let selected = Self::select_roaming_key(labels, cancellation, interaction).await?;
        Ok(keys
            .into_iter()
            .nth(selected)
            .ok_or(OperationRejectionReason::RoamingKeySelectionNotOffered)?
            .0
            .into())
    }

    async fn select_roaming_key(
        labels: Vec<String>,
        cancellation: &CancellationToken,
        interaction: &mut impl ProfileSetupInteractionHandler,
    ) -> Result<usize, ApplicationError> {
        let index = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(ApplicationError::OperationCanceled),
            result = interaction.select_roaming_key(labels) => result?,
        };
        Self::check_cancellation(cancellation)?;
        Ok(index)
    }

    async fn create_passkey(
        &self,
        cancellation: &CancellationToken,
        fido_target: &mut FidoOperationTarget,
        draft: ProfileDraft,
    ) -> Result<RoamingKeyReadyProfileDraft, ApplicationError> {
        self.roaming_key_service
            .run_with_cancellable_wait(cancellation, |service| async {
                let challenge = Challenge::generate().into_bytes();
                let expected_client_data =
                    CollectedClientData::create(&challenge, Passkey::WEB_AUTHN_ORIGIN)
                        .and_then(ClientData::try_from)
                        .map_err(|error| {
                            ApplicationError::InvalidAuthenticatorResponse(error.into())
                        })?;
                let request_client_data = expected_client_data.clone();
                let user = Self::new_passkey_user_entity();
                let cose_algorithm = Passkey::cose_algorithm_for_signature_algorithm(
                    &draft.roaming_key_signature_algorithm(),
                )
                .expect("Passkey algorithm was validated before setup");
                let result = service
                    .passkey()
                    .make_credential(
                        PublicKeyCredentialCreationOptions::new(
                            PublicKeyCredentialRpEntity::new("Keyringd").with_id(Passkey::RP_ID),
                            user.clone(),
                            challenge,
                            vec![PublicKeyCredentialParameters::new(
                                PublicKeyCredentialType::PublicKey,
                                cose_algorithm,
                            )],
                        )
                        .with_extensions(
                            AuthenticationExtensionsClientInputs::default()
                                .with_large_blob(LargeBlobInput::request_support(
                                    LargeBlobSupport::Preferred,
                                ))
                                .with_credential_protection_policy(
                                    CredentialProtectionPolicy::UserVerificationRequired,
                                )
                                .with_enforce_credential_protection_policy(false),
                        )
                        .with_timeout(300_000)
                        .with_authenticator_selection(
                            AuthenticatorSelectionCriteria::default()
                                .with_resident_key(ResidentKeyRequirement::Required)
                                .with_require_resident_key(true)
                                .with_user_verification(UserVerificationRequirement::Required),
                        )
                        .with_hints(fido_target.hints()),
                        std::sync::Arc::new(move |_: &[u8]| Ok(request_client_data.clone())),
                    )
                    .await?;
                let credential = result.credential();
                if credential.response().client_data_json() != expected_client_data.as_bytes() {
                    return Err(ApplicationError::InvalidAuthenticatorResponse(
                        "authenticator result does not match the requested client data".into(),
                    ));
                }
                remember_passkey_target(
                    fido_target,
                    credential
                        .response()
                        .transports()
                        .iter()
                        .find(|transport| {
                            transport.as_str()
                                == if matches!(fido_target, FidoOperationTarget::Hybrid) {
                                    "hybrid"
                                } else {
                                    "usb"
                                }
                        })
                        .or_else(|| credential.response().transports().first())
                        .expect("validated transport"),
                    result.usb_device_handle(),
                )?;
                let authenticator_data =
                    credential
                        .response()
                        .authenticator_data()
                        .map_err(|error| {
                            ApplicationError::InvalidAuthenticatorResponse(error.into())
                        })?;
                let attested = authenticator_data
                    .attested_credential_data()
                    .ok_or_else(|| {
                        ApplicationError::InvalidAuthenticatorResponse(
                            "authenticator omitted attested credential data".into(),
                        )
                    })?;
                let attestation = PasskeyAttestationResponse::new(
                    credential.response().attestation_object().to_vec(),
                    credential.response().client_data_json().to_vec(),
                )
                .map_err(|e| ApplicationError::InvalidAuthenticatorResponse(e.into()))?;
                let credential_public_key = attested.credential_public_key();
                if credential_public_key.algorithm() != cose_algorithm {
                    return Err(ApplicationError::InvalidAuthenticatorResponse(
                        "authenticator returned a different public-key algorithm".into(),
                    ));
                }
                let public_key =
                    credential_public_key
                        .ecdsa_sec1_public_key()
                        .map_err(|error| {
                            ApplicationError::InvalidAuthenticatorResponse(error.into())
                        })?;
                let roaming_key = Passkey::new(
                    draft.roaming_key_signature_algorithm(),
                    CredentialId::new(credential.raw_id().to_vec()),
                    user.id().to_vec(),
                    public_key,
                )
                .map_err(|error| ApplicationError::InvalidAuthenticatorResponse(error.into()))?;
                let roaming_key = roaming_key
                    .with_attestation_response(attestation)
                    .map_err(|e| ApplicationError::InvalidAuthenticatorResponse(e.into()))?;
                Ok(draft.with_roaming_key(RoamingKey::Passkey(roaming_key)))
            })
            .await
    }

    fn passkey_selection_labels(responses: &[AssertionResponse]) -> Vec<String> {
        use base64::Engine;
        use std::collections::HashSet;

        let candidates = responses.iter().map(|response| {
            let name = response
                .user()
                .and_then(|user| user.display_name().or_else(|| user.name()))
                .filter(|name| !name.trim().is_empty())
                .unwrap_or("Passkey");
            (name, response.credential().id())
        });
        // Reserve original labels before generating replacements.
        let mut used = HashSet::new();
        let mut repeated = HashSet::new();
        for (label, _) in candidates.clone() {
            if !used.insert(label.to_owned()) {
                repeated.insert(label);
            }
        }
        candidates
            .map(|(label, id)| {
                if !repeated.contains(label) {
                    return label.to_owned();
                }
                let id = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(id);
                let base = format!("{label} (ID {})", &id[..id.len().min(12)]);
                let mut label = base.clone();
                let mut suffix = 2;
                while !used.insert(label.clone()) {
                    label = format!("{base} ({suffix})");
                    suffix += 1;
                }
                label
            })
            .collect()
    }

    async fn recover_passkey(
        &self,
        fido_target: &mut FidoOperationTarget,
        draft: ProfileDraft,
        cancellation: &CancellationToken,
        interaction: &mut impl ProfileSetupInteractionHandler,
    ) -> Result<RoamingKeyReadyProfileDraft, ApplicationError> {
        let challenge = Challenge::generate();
        interaction.report_progress(ProfileSetupProgress::DiscoveringPasskey);
        Self::check_cancellation(cancellation)?;
        let assertions = self
            .roaming_key_service
            .run_with_cancellable_wait(cancellation, |service| async {
                let options = passkey_assertion_options(challenge.as_bytes(), &fido_target.hints())
                    .with_extensions(
                        AuthenticationExtensionsClientInputs::default()
                            .with_large_blob(LargeBlobInput::request_read()),
                    );
                PasskeyAssertionProvider::new(service.passkey(), fido_target)
                    .get_assertions(
                        options,
                        std::sync::Arc::new(|challenge: &[u8]| {
                            Ok(ClientData::from_bytes(challenge.to_vec()))
                        }),
                    )
                    .await
            })
            .await?;
        if assertions.responses().is_empty() {
            return Err(ApplicationError::PasskeyCredentialNotFound);
        }
        let selected = if assertions.responses().len() == 1 {
            0
        } else if let Some(index) = assertions
            .responses()
            .iter()
            .position(|response| response.user_selected() == Some(true))
        {
            index
        } else {
            let labels = Self::passkey_selection_labels(assertions.responses());
            Self::select_roaming_key(labels, cancellation, interaction).await?
        };
        let response = assertions
            .responses()
            .get(selected)
            .ok_or(OperationRejectionReason::RoamingKeySelectionNotOffered)?;
        let assertion = assertions.select(Some(response.credential().id()))?;
        Self::check_cancellation(cancellation)?;
        let recovered_attestation = match assertion.response().large_blob() {
            Some(LargeBlobOutput::Read(Some(bytes))) => PasskeyAttestationResponse::from_large_blob(bytes)
                .and_then(|attestation| {
                    attestation
                        .verify_assertion(&assertion)
                        .map(|key| (attestation, key))
                })
                .map(Some)
                .unwrap_or_else(|error| {
                    tracing::warn!(%error, "ignoring unusable Passkey attestation from largeBlob");
                    None
                }),
            _ => None,
        };
        let (attestation, public_key) = if let Some((attestation, key)) = recovered_attestation {
            (Some(attestation), key)
        } else {
            interaction.report_progress(ProfileSetupProgress::RecoveringPasskeyPublicKey);
            (
                None,
                self.recover_public_key(cancellation, fido_target, &assertion)
                    .await?,
            )
        };
        let user_handle = assertion
            .response()
            .user()
            .map(|user| user.id().to_vec())
            .ok_or_else(|| {
                ApplicationError::InvalidAuthenticatorResponse(
                    "passkey credential did not return a user handle".into(),
                )
            })?;
        if user_handle.len() != Passkey::USER_HANDLE_LEN {
            return Err(ApplicationError::InvalidAuthenticatorResponse(
                "passkey credential uses an unsupported user identity".into(),
            ));
        }
        let credential = assertion.credential();
        // Both paths above return verified uncompressed SEC1 points. The SSH
        // encoding preference is independent of the credential's actual curve.
        let webauthn = draft
            .roaming_key_signature_algorithm()
            .is_webauthn_sk_ecdsa();
        let algorithm = match (public_key.len(), webauthn) {
            (65, false) => SshSignatureAlgorithm::SkEcdsaSha2NistP256,
            (97, false) => SshSignatureAlgorithm::SkEcdsaSha2NistP384,
            (65, true) => SshSignatureAlgorithm::WebAuthnSkEcdsaSha2NistP256,
            (97, true) => SshSignatureAlgorithm::WebAuthnSkEcdsaSha2NistP384,
            _ => {
                return Err(ApplicationError::InvalidAuthenticatorResponse(
                    "unsupported Passkey point".into(),
                ));
            }
        };
        let roaming_key = Passkey::new(
            algorithm,
            CredentialId::new(credential.id().to_vec()),
            user_handle,
            public_key,
        )
        .map_err(|error| ApplicationError::InvalidAuthenticatorResponse(error.into()))?;
        let roaming_key = if let Some(attestation) = attestation {
            roaming_key
                .with_attestation_response(attestation)
                .map_err(|e| ApplicationError::InvalidAuthenticatorResponse(e.into()))?
        } else {
            roaming_key
        };
        Ok(draft.with_roaming_key(RoamingKey::Passkey(roaming_key)))
    }

    async fn recover_public_key(
        &self,
        cancellation: &CancellationToken,
        fido_target: &mut FidoOperationTarget,
        assertion1: &GetAssertionResult,
    ) -> Result<Vec<u8>, ApplicationError> {
        self.roaming_key_service
            .run_with_cancellable_wait(cancellation, |service| async {
                let signed_data1 = assertion1.signed_data();
                use keyringd_ssh_agent_protocol::SshEllipticCurve::{NistP256, NistP384};
                let candidates = [NistP256, NistP384]
                    .into_iter()
                    .filter_map(|curve| {
                        crypto::RecoveryCandidates::from_signature(
                            curve,
                            &signed_data1,
                            assertion1.response().signature(),
                        )
                        .ok()
                    })
                    .collect::<Vec<_>>();
                if candidates.is_empty() {
                    return Err(ApplicationError::InvalidAuthenticatorResponse(
                        "no supported Passkey curve".into(),
                    ));
                }
                let challenge2 = Challenge::generate();
                let credential = assertion1.credential();
                let options =
                    passkey_assertion_options(challenge2.as_bytes(), &fido_target.hints())
                        .with_allow_credentials(vec![credential.clone()]);
                let assertions = PasskeyAssertionProvider::new(service.passkey(), fido_target)
                    .get_assertions(
                        options,
                        std::sync::Arc::new(|challenge: &[u8]| {
                            Ok(ClientData::from_bytes(challenge.to_vec()))
                        }),
                    )
                    .await?;
                let assertion2 = assertions.select(Some(credential.id()))?;
                let signed_data2 = assertion2.signed_data();
                let mut matches = candidates.iter().filter_map(|set| {
                    set.identify(&signed_data2, assertion2.response().signature())
                        .ok()
                });
                match (matches.next(), matches.next()) {
                    (Some(key), None) => Ok(key),
                    _ => Err(ApplicationError::InvalidAuthenticatorResponse(
                        "could not uniquely recover the Passkey public key".into(),
                    )),
                }
            })
            .await
    }

    async fn provision_and_commit_profile(
        &self,
        context: &D::OperationContext,
        cancellation: &CancellationToken,
        fido_target: &mut FidoOperationTarget,
        configured: DeviceKeyConfiguredProfileDraft,
        roaming_key_choice: RoamingKeyChoice,
        mut report_progress: impl FnMut(ProfileSetupProgress) + Send,
    ) -> Result<Profile, ApplicationError> {
        let DeviceKeyConfiguredProfileDraft {
            draft,
            config,
            algorithm,
        } = configured;
        report_progress(ProfileSetupProgress::ProvisioningDeviceKey);
        Self::check_cancellation(cancellation)?;
        let DeviceKeyMaterial { handle, public_key } = self
            .device_key_service
            .generate_key(
                context,
                DeviceKeyGenerationRequest {
                    profile_name: draft.display_name(),
                    reason: DeviceKeyGenerationReason::InitialSetup,
                    algorithm,
                    local_authentication: config.local_authentication,
                },
            )
            .await
            .map_err(|error| {
                ApplicationError::from_device_key_error(self.device_key_service, error)
            })?;
        let result = async {
            let certificate = self
                .roaming_key_service
                .run_with_cancellable_wait(cancellation, |service| async {
                    let application = config
                        .signature_algorithm
                        .is_sk_ecdsa()
                        .then_some(Passkey::RP_ID);
                    let mut issuer =
                        DeviceKeyCertificateIssuer::new(service, fido_target, draft.roaming_key());
                    match roaming_key_choice {
                        RoamingKeyChoice::CreateNew => {
                            issuer
                                .issue_and_try_write_attestation(&public_key, application)
                                .await
                        }
                        RoamingKeyChoice::Existing => issuer.issue(&public_key, application).await,
                    }
                })
                .await?;
            let device_key = DeviceKey::new(
                handle.clone(),
                certificate,
                config.local_authentication,
                config.signature_algorithm,
            )
            .map_err(|error| ApplicationError::InvariantViolation(error.into()))?;
            let provisioned = draft.with_device_key(device_key);
            report_progress(ProfileSetupProgress::CommittingProfile);
            self.commit_profile(cancellation, provisioned).await
        }
        .await;
        if let Err(error) = &result
            && !matches!(error, ApplicationError::ProfileDurabilityUncertain(_))
        {
            delete_key_best_effort(self.device_key_service, context, &handle).await;
        }
        result
    }

    async fn commit_profile(
        &self,
        cancellation: &CancellationToken,
        draft: DeviceKeyReadyProfileDraft,
    ) -> Result<Profile, ApplicationError> {
        let mut update = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(ApplicationError::OperationCanceled),
            update = self.profiles.begin_update() => update,
        };
        Self::check_cancellation(cancellation)?;
        let profile = draft
            .complete()
            .map_err(|error| ApplicationError::InvariantViolation(error.into()))?;
        update.add_profile(profile.clone());
        update.commit()?;
        Ok(profile)
    }

    fn check_cancellation(cancellation: &CancellationToken) -> Result<(), ApplicationError> {
        if cancellation.is_cancelled() {
            Err(ApplicationError::OperationCanceled)
        } else {
            Ok(())
        }
    }

    fn new_passkey_user_entity() -> PublicKeyCredentialUserEntity {
        let mut user_handle = [0; Passkey::USER_HANDLE_LEN];
        getrandom::fill(&mut user_handle)
            .expect("the operating system random source must be available");
        let display_name = Self::roaming_key_display_name(std::time::SystemTime::now());
        PublicKeyCredentialUserEntity::new(display_name.clone(), user_handle.to_vec(), display_name)
    }

    fn roaming_key_display_name(created_at: std::time::SystemTime) -> String {
        let utc = time::OffsetDateTime::from(created_at);
        let local =
            time::UtcOffset::local_offset_at(utc).map_or(utc, |offset| utc.to_offset(offset));
        let timestamp = local
            .format(time::macros::format_description!(
                "[year]-[month]-[day] [hour]:[minute]:[second]"
            ))
            .expect("the Roaming Key timestamp format must be valid");
        format!("Keyringd — {timestamp}")
    }
}

#[cfg(test)]
mod tests {
    use super::{AssertionResponse, SetupProfileExecution};
    use crate::test_support::{MockDeviceKeyService, TestPasskeyService, TestPivService};
    use keyringd_fido::webauthn::{
        PublicKeyCredentialDescriptor, PublicKeyCredentialType, PublicKeyCredentialUserEntity,
    };
    use keyringd_fido::{AuthenticatorData, ctap::AuthenticatorGetAssertionResponse};

    keyringd_testkit::scenario! {
        group "Passkey recovery labels" {
            case "The authenticator returns duplicate and missing names" {
                verify "preserve order, disambiguate colliding prefixes and fall back to account names" {
                    let response = |id, display: Option<&str>, name: Option<&str>| {
                        let mut user = PublicKeyCredentialUserEntity::from_id(vec![7; 32]);
                        if let Some(name) = name { user = user.with_name(name); }
                        if let Some(display) = display { user = user.with_display_name(display); }
                        let response = AuthenticatorGetAssertionResponse::new(
                            Some(PublicKeyCredentialDescriptor::new(PublicKeyCredentialType::PublicKey, id)),
                            AuthenticatorData::from_bytes(&[0; 37]).unwrap(),
                            vec![3],
                        ).with_user(user);
                        AssertionResponse::from_ctap(response, None).unwrap()
                    };
                    let mut second_id = vec![0; 10];
                    second_id[9] = 1;
                    let responses = [
                        response(vec![0; 10], Some("Work"), Some("Account")),
                        response(second_id, Some("Work"), None),
                        response(vec![1], Some("Work (ID AAAAAAAAAAAA)"), None),
                        response(vec![2], Some("Work (ID AAAAAAAAAAAA) (2)"), None),
                        response(vec![3], None, Some("Account")),
                        response(vec![4], Some("   "), None),
                    ];
                    assert_eq!(
                        SetupProfileExecution::<MockDeviceKeyService, TestPasskeyService, TestPivService>::passkey_selection_labels(&responses),
                        ["Work (ID AAAAAAAAAAAA) (3)", "Work (ID AAAAAAAAAAAA) (4)",
                         "Work (ID AAAAAAAAAAAA)", "Work (ID AAAAAAAAAAAA) (2)", "Account", "Passkey"]
                    );
                }
            }
        }
    }
}
