use super::management_key_update::ManagementKeyUpdate;
use crate::PivError;
use yubikit::{
    piv::{ManagementKey, ManagementKeyType, ObjectId, PivSession},
    piv_util,
    smartcard::SmartCardConnection,
};
use zeroize::Zeroizing;

/// Reads and writes Yubico's PIV Manager (PIVMAN) objects on the YubiKey.
///
/// During setup, the caller stores and verifies the new management key in the
/// PIN-protected object before activating it, then publishes the public metadata.
pub(super) struct PivmanStorage<'a, C: SmartCardConnection> {
    session: &'a mut PivSession<C>,
}

impl<'a, C: SmartCardConnection> PivmanStorage<'a, C> {
    const ADMIN_DATA: u32 = 0x5fff00;

    pub(super) fn new(session: &'a mut PivSession<C>) -> Self {
        Self { session }
    }

    pub(super) fn read_management_key(
        &mut self,
        algorithm: ManagementKeyType,
    ) -> Result<ManagementKey, PivError> {
        let entries = Zeroizing::new(piv_util::get_pivman_protected_data(self.session)?);
        entries
            .iter()
            .find(|(tag, _)| *tag == piv_util::TAG_PIVMAN_KEY)
            .map(|(_, bytes)| ManagementKey::new(algorithm, bytes))
            .transpose()?
            .ok_or(PivError::PinProtectionRequired)
    }

    pub(super) fn prepare_management_key_update(
        &mut self,
        algorithm: ManagementKeyType,
    ) -> Result<ManagementKeyUpdate, PivError> {
        let public = piv_util::get_pivman_data(self.session)
            .map_err(|source| PivError::Storage(source.into()))?;
        let protected = Zeroizing::new(
            piv_util::get_pivman_protected_data(self.session)
                .map_err(|source| PivError::Storage(source.into()))?,
        );
        let mut bytes = Zeroizing::new(vec![0; algorithm.key_len()]);
        getrandom::fill(&mut bytes).map_err(PivError::backend)?;
        ManagementKeyUpdate::encode(public, &protected, algorithm, &bytes)
    }

    // Store and verify the random key before activating it. YubiKit's combined
    // setter activates first, which risks losing the only copy on disconnect.
    pub(super) fn write_management_key(
        &mut self,
        update: &ManagementKeyUpdate,
    ) -> Result<(), PivError> {
        self.session
            .put_object(ObjectId::Printed, Some(&update.protected_data))?;
        let saved = Zeroizing::new(self.session.get_object(ObjectId::Printed)?);
        if saved.as_slice() != update.protected_data.as_slice() {
            return Err(PivError::Storage(
                "PIVMAN protected data readback mismatch".into(),
            ));
        }

        Ok(())
    }

    pub(super) fn write_management_key_metadata(
        &mut self,
        update: &ManagementKeyUpdate,
    ) -> Result<(), PivError> {
        self.session
            .put_object_raw(Self::ADMIN_DATA, Some(&update.admin_data))?;
        if !piv_util::has_stored_key(&piv_util::get_pivman_data(self.session)?) {
            return Err(PivError::Storage(
                "PIVMAN metadata readback mismatch".into(),
            ));
        }

        Ok(())
    }
}
