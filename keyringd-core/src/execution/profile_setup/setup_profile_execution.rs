use super::DeviceKeyConfiguredProfileDraft;
use super::DeviceKeyReadyProfileDraft;
use super::ProfileDraft;
use super::RoamingKeyReadyProfileDraft;
use crate::application::PasskeyCredentialCandidate;
use crate::application::ProfileSetupRequest;
use crate::application::{ApplicationError, OperationRejectionReason, ProfileStore};
use crate::application::{
    PivCandidate, ProfileSetupFailure, ProfileSetupInteraction, ProfileSetupProgress,
    RoamingKeyChoice, RoamingKeyMethod,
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
use crate::service::{DeviceKeyService, PasskeyService, RoamingKeyServices};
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
use keyringd_fido_client::{ClientData, GetAssertionResult};
use keyringd_ssh_agent_protocol::SshSignatureAlgorithm;
use tokio_util::sync::CancellationToken;

/// Completes one profile registration, including passkey selection and cleanup of uncommitted keys.
pub(crate) struct SetupProfileExecution<'a, D: DeviceKeyService, F> {
    scope: ExecutionScope,
    device_key_service: &'a D,
    roaming_keys: &'a RoamingKeyServices<F>,
    profiles: &'a ProfileStore,
}

impl<'a, D: DeviceKeyService, F> SetupProfileExecution<'a, D, F> {
    pub(crate) fn new(
        device_key_service: &'a D,
        roaming_keys: &'a RoamingKeyServices<F>,
        profiles: &'a ProfileStore,
    ) -> Self {
        Self {
            scope: ExecutionScope::new("setup_profile"),
            device_key_service,
            roaming_keys,
            profiles,
        }
    }
}

impl<D: DeviceKeyService, F: PasskeyService> SetupProfileExecution<'_, D, F> {
    pub(crate) async fn execute(
        self,
        context: &D::OperationContext,
        cancellation: &CancellationToken,
        request: ProfileSetupRequest,
        interaction: impl ProfileSetupInteraction,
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
        mut interaction: impl ProfileSetupInteraction,
    ) -> Result<Profile, ApplicationError> {
        interaction.report_progress(ProfileSetupProgress::Starting);
        check_cancellation(cancellation)?;
        let name = request.display_name.trim();
        Profile::validate_display_name(name)
            .map_err(|_| OperationRejectionReason::InvalidProfileName)?;
        let mut fido_target = FidoOperationTarget::Unselected;
        let roaming_key_ready = match request.method {
            RoamingKeyMethod::Passkey {
                transport,
                signature_algorithm,
            } => {
                Passkey::curve_for_signature_algorithm(&signature_algorithm).map_err(|_| {
                    OperationRejectionReason::UnsupportedRoamingKeySignatureAlgorithm
                })?;
                let draft =
                    ProfileDraft::new(ProfileId::new(), name.to_owned(), signature_algorithm);
                fido_target = transport.into();
                match request.roaming_key {
                    RoamingKeyChoice::CreateNew => {
                        interaction.report_progress(ProfileSetupProgress::CreatingPasskey);
                        check_cancellation(cancellation)?;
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
            method => match self
                .prepare_piv(&method, request.roaming_key, cancellation, &mut interaction)
                .await?
            {
                Some(key) => {
                    ProfileDraft::new(ProfileId::new(), name.to_owned(), key.signature_algorithm())
                        .with_roaming_key(RoamingKey::Piv(key))
                }
                None => {
                    fido_target = crate::application::PasskeyTransport::Usb.into();
                    let draft = ProfileDraft::new(
                        ProfileId::new(),
                        name.to_owned(),
                        SshSignatureAlgorithm::SkEcdsaSha2NistP256,
                    );
                    self.recover_passkey(&mut fido_target, draft, cancellation, &mut interaction)
                        .await?
                }
            },
        };
        check_cancellation(cancellation)?;
        let config = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(ApplicationError::OperationCanceled),
            result = interaction.configure_device_key() => result?,
        };
        check_cancellation(cancellation)?;
        self.provision_and_commit_profile(
            context,
            cancellation,
            &mut fido_target,
            roaming_key_ready.with_device_key_config(config)?,
            request.roaming_key,
            |step| interaction.report_progress(step),
        )
        .await
    }

    async fn prepare_piv(
        &self,
        method: &RoamingKeyMethod,
        intent: RoamingKeyChoice,
        cancellation: &CancellationToken,
        interaction: &mut impl ProfileSetupInteraction,
    ) -> Result<Option<crate::model::roaming_key::PivKey>, ApplicationError> {
        let invalid = || ApplicationError::InvariantViolation("invalid PIV setup selection".into());
        let creating = matches!(method, RoamingKeyMethod::CreatePiv { .. });
        if creating != (intent == RoamingKeyChoice::CreateNew) {
            return Err(invalid());
        }
        let Some(service) = self
            .roaming_keys
            .piv
            .clone()
            .filter(|s| s.enrollment().is_some())
        else {
            return if creating {
                Err(ApplicationError::Piv("PIV service unavailable".into()))
            } else {
                Ok(None)
            };
        };
        if let RoamingKeyMethod::CreatePiv { p384 } = *method {
            let mut previous = None;
            let serial = loop {
                check_cancellation(cancellation)?;
                let scan = service.clone();
                let devices = self
                    .roaming_keys
                    .run_with_cancellable_wait(cancellation, |_| async move {
                        tokio::task::spawn_blocking(move || {
                            scan.enrollment().ok_or_else(invalid)?.creation_devices()
                        })
                        .await
                        .map_err(|err| ApplicationError::Piv(err.into()))?
                    })
                    .await?;
                check_cancellation(cancellation)?;

                if let [serial] = devices.as_slice() {
                    break *serial;
                }
                let progress = ProfileSetupProgress::WaitingForPiv {
                    multiple: !devices.is_empty(),
                };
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
            let token = cancellation.clone();
            let action = crate::application::ActionId::current();
            let key = self
                .roaming_keys
                .run_with_cancellable_wait(cancellation, |_| async move {
                    tokio::task::spawn_blocking(move || {
                        let create = || {
                            service
                                .enrollment()
                                .ok_or_else(invalid)?
                                .create(serial, p384, &token)
                        };
                        match action {
                            Some(id) => id.sync_scope(create),
                            None => create(),
                        }
                    })
                    .await
                    .map_err(|err| ApplicationError::Piv(err.into()))?
                })
                .await?;
            if key.signature_algorithm()
                != if p384 {
                    SshSignatureAlgorithm::EcdsaSha2NistP384
                } else {
                    SshSignatureAlgorithm::EcdsaSha2NistP256
                }
            {
                return Err(invalid());
            }

            return Ok(Some(key));
        }
        let scan = service.clone();
        let mut candidates = self
            .roaming_keys
            .run_with_cancellable_wait(cancellation, |_| async move {
                tokio::task::spawn_blocking(move || {
                    scan.enrollment().ok_or_else(invalid)?.recovery_candidates()
                })
                .await
                .map_err(|err| ApplicationError::Piv(err.into()))?
            })
            .await?;
        check_cancellation(cancellation)?;

        if candidates.is_empty() {
            return Ok(None);
        }
        candidates.push(PivCandidate::FindPasskey);
        let selected = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(ApplicationError::OperationCanceled),
            choice = interaction.select_piv(candidates.clone()) => choice?,
        };
        check_cancellation(cancellation)?;
        match (
            method,
            candidates.into_iter().nth(selected).ok_or_else(invalid)?,
        ) {
            (RoamingKeyMethod::DiscoverUsb, PivCandidate::FindPasskey) => Ok(None),
            (RoamingKeyMethod::DiscoverUsb, PivCandidate::Recover { key, .. }) => Ok(Some(key)),
            _ => Err(invalid()),
        }
    }

    async fn create_passkey(
        &self,
        cancellation: &CancellationToken,
        fido_target: &mut FidoOperationTarget,
        draft: ProfileDraft,
    ) -> Result<RoamingKeyReadyProfileDraft, ApplicationError> {
        self.roaming_keys
            .run_with_cancellable_wait(cancellation, |passkey_service| async {
                let challenge = Challenge::generate().into_bytes();
                let expected_client_data =
                    CollectedClientData::create(&challenge, Passkey::WEB_AUTHN_ORIGIN)
                        .and_then(ClientData::try_from)
                        .map_err(|error| {
                            ApplicationError::InvalidAuthenticatorResponse(error.into())
                        })?;
                let request_client_data = expected_client_data.clone();
                let user = new_user_entity();
                let cose_algorithm = Passkey::cose_algorithm_for_signature_algorithm(
                    &draft.roaming_key_signature_algorithm(),
                )
                .expect("Passkey algorithm was validated before setup");
                let result = passkey_service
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

    async fn recover_passkey(
        &self,
        fido_target: &mut FidoOperationTarget,
        draft: ProfileDraft,
        cancellation: &CancellationToken,
        interaction: &mut impl ProfileSetupInteraction,
    ) -> Result<RoamingKeyReadyProfileDraft, ApplicationError> {
        let challenge = Challenge::generate();
        interaction.report_progress(ProfileSetupProgress::DiscoveringPasskey);
        check_cancellation(cancellation)?;
        let assertions = self
            .roaming_keys
            .run_with_cancellable_wait(cancellation, |passkey_service| async {
                let options = passkey_assertion_options(challenge.as_bytes(), &fido_target.hints())
                    .with_extensions(
                        AuthenticationExtensionsClientInputs::default()
                            .with_large_blob(LargeBlobInput::request_read()),
                    );
                PasskeyAssertionProvider::new(passkey_service, fido_target)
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
            let mut candidates = assertions
                .responses()
                .iter()
                .map(PasskeyCredentialCandidate::from_assertion)
                .collect::<Vec<_>>();
            PasskeyCredentialCandidate::make_labels_unique(&mut candidates);
            let id = tokio::select! {
                biased;
                _ = cancellation.cancelled() => return Err(ApplicationError::OperationCanceled),
                result = interaction.select_credential(candidates) => result?,
            };
            assertions
                .responses()
                .iter()
                .position(|response| response.credential().id() == id.as_bytes())
                .ok_or(ApplicationError::OperationRejected(
                    OperationRejectionReason::PasskeySelectionNotOffered,
                ))?
        };
        let assertion =
            assertions.select(Some(assertions.responses()[selected].credential().id()))?;
        check_cancellation(cancellation)?;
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
        self.roaming_keys
            .run_with_cancellable_wait(cancellation, |passkey_service| async {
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
                let assertions = PasskeyAssertionProvider::new(passkey_service, fido_target)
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
        check_cancellation(cancellation)?;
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
                .roaming_keys
                .run_with_cancellable_wait(cancellation, |passkey_service| async {
                    let application = config
                        .signature_algorithm
                        .is_sk_ecdsa()
                        .then_some(Passkey::RP_ID);
                    let mut issuer = DeviceKeyCertificateIssuer::new(
                        PasskeyAssertionProvider::new(passkey_service, fido_target),
                        draft.roaming_key(),
                        self.roaming_keys.piv.as_ref(),
                    );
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
        check_cancellation(cancellation)?;
        let profile = draft
            .complete()
            .map_err(|error| ApplicationError::InvariantViolation(error.into()))?;
        update.add_profile(profile.clone());
        update.commit()?;
        Ok(profile)
    }
}

fn check_cancellation(cancellation: &CancellationToken) -> Result<(), ApplicationError> {
    if cancellation.is_cancelled() {
        Err(ApplicationError::OperationCanceled)
    } else {
        Ok(())
    }
}

fn new_user_entity() -> PublicKeyCredentialUserEntity {
    let created_at = time::OffsetDateTime::now_local()
        .expect("the local UTC offset must be available")
        .format(time::macros::format_description!(
            "[year]-[month]-[day] [hour]:[minute]:[second]"
        ))
        .expect("the Passkey timestamp format must be valid");
    let mut user_handle = [0; Passkey::USER_HANDLE_LEN];
    getrandom::fill(&mut user_handle)
        .expect("the operating system random source must be available");
    user_entity_at(user_handle, &created_at)
}

fn user_entity_at(
    user_handle: [u8; Passkey::USER_HANDLE_LEN],
    created_at: &str,
) -> PublicKeyCredentialUserEntity {
    let display_name = format!("Keyringd — {created_at}");
    PublicKeyCredentialUserEntity::new(display_name.clone(), user_handle.to_vec(), display_name)
}
