use crate::{ManagementKey, PivCurve, PivPin, YubiKeyPiv};
use anyhow::Result;
use keyringd_core::{
    application::{ApplicationError, PivCandidate, PivFailure},
    model::roaming_key::PivKey,
    service::{PivEnrollment, PivService},
};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use yubikit::{
    piv::PivError,
    platform::pcsc::{PcscError, is_reader_usb, list_readers},
};
use zeroize::Zeroizing;

type Prompt = dyn Fn(u32, Option<usize>) -> Result<Zeroizing<String>> + Send + Sync;

/// Resolve readers on every operation. A persisted slot alone never identifies a token.
pub struct DesktopPiv {
    prompt: Arc<Prompt>,
}
impl DesktopPiv {
    pub fn new(
        prompt: impl Fn(u32, Option<usize>) -> Result<Zeroizing<String>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            prompt: Arc::new(prompt),
        }
    }
    fn tokens(&self) -> Result<Vec<(u32, YubiKeyPiv)>> {
        let mut tokens = Vec::new();
        // A host without PC/SC can still recover FIDO credentials over USB.
        let readers = match list_readers() {
            Err(PcscError::Pcsc(pcsc::Error::NoService | pcsc::Error::ServiceStopped)) => {
                return Ok(tokens);
            }
            other => other?,
        };
        for reader in readers.into_iter().filter(|r| is_reader_usb(r)) {
            let Ok(serial) = YubiKeyPiv::reader_serial(&reader) else {
                continue;
            };
            let prompt = self.prompt.clone();
            tokens.push((
                serial,
                YubiKeyPiv::new(reader, serial, move || {
                    Ok(PivPin::new(&prompt(serial, None)?)?)
                }),
            ));
        }
        Ok(tokens)
    }
    fn sign_matching(&self, key: &PivKey, data: &[u8]) -> Result<Vec<u8>> {
        for (_, token) in self.tokens()? {
            if token.discover()?.contains(key) {
                return token.sign_message(key, data);
            }
        }
        anyhow::bail!(PivFailure::Changed)
    }
}
fn failure(error: anyhow::Error) -> ApplicationError {
    let error = match error.downcast::<ApplicationError>() {
        Ok(e) => return e,
        Err(e) => e,
    };
    let error = match error.downcast::<PivFailure>() {
        Ok(e) => return ApplicationError::Piv(e.into()),
        Err(e) => e,
    };
    if let Some(PivError::InvalidPin(count)) = error.downcast_ref::<PivError>() {
        return ApplicationError::Piv(
            if *count == 0 {
                PivFailure::Blocked
            } else {
                PivFailure::Pin(*count)
            }
            .into(),
        );
    }
    ApplicationError::Piv(error.into())
}
impl PivEnrollment for DesktopPiv {
    fn creation_devices(&self) -> Result<Vec<u32>, ApplicationError> {
        Ok(self
            .tokens()
            .map_err(failure)?
            .into_iter()
            .map(|(serial, _)| serial)
            .collect())
    }
    fn recovery_candidates(&self) -> Result<Vec<PivCandidate>, ApplicationError> {
        let mut candidates = Vec::new();
        for (serial, token) in self.tokens().map_err(failure)? {
            candidates.extend(
                token
                    .discover()
                    .map_err(failure)?
                    .into_iter()
                    .map(|key| PivCandidate::Recover { serial, key }),
            );
        }
        Ok(candidates)
    }
    fn create(
        &self,
        serial: u32,
        p384: bool,
        cancellation: &CancellationToken,
    ) -> Result<PivKey, ApplicationError> {
        let tokens = self.tokens().map_err(failure)?;
        let [(id, token)] = tokens.as_slice() else {
            return Err(ApplicationError::Piv(PivFailure::Changed.into()));
        };
        if *id != serial {
            return Err(ApplicationError::Piv(PivFailure::Changed.into()));
        }
        let check = || -> Result<()> {
            anyhow::ensure!(
                !cancellation.is_cancelled(),
                ApplicationError::OperationCanceled
            );
            Ok(())
        };
        check().map_err(failure)?;
        token
            .create(
                if p384 { PivCurve::P384 } else { PivCurve::P256 },
                None,
                |kind| {
                    check()?;
                    let value = (self.prompt)(serial, Some(kind.key_len() * 2))?;
                    anyhow::ensure!(
                        value.len() == kind.key_len() * 2
                            && value.bytes().all(|b| b.is_ascii_hexdigit()),
                        PivFailure::Management
                    );
                    let mut bytes = Zeroizing::new(Vec::with_capacity(kind.key_len()));
                    for i in (0..value.len()).step_by(2) {
                        bytes.push(u8::from_str_radix(&value[i..i + 2], 16)?);
                    }
                    Ok(ManagementKey::new(kind, &bytes)?)
                },
                check,
            )
            .map_err(failure)
    }
}
impl PivService for DesktopPiv {
    fn enrollment(&self) -> Option<&dyn PivEnrollment> {
        Some(self)
    }
    fn sign(
        &self,
        key: &PivKey,
        data: &[u8],
    ) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
        self.sign_matching(key, data).map_err(|e| failure(e).into())
    }
}
