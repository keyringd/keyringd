use super::pivman_data::PivmanData;
use crate::PivError;
use yubikit::{
    piv::{ManagementKey, ManagementKeyType, ObjectId, PivSession},
    piv_util,
    smartcard::SmartCardConnection,
};
use zeroize::Zeroizing;

pub(super) struct PivmanStorage<'a, C: SmartCardConnection> {
    session: &'a mut PivSession<C>,
}

impl<'a, C: SmartCardConnection> PivmanStorage<'a, C> {
    const ADMIN_DATA: u32 = 0x5fff00;

    pub(super) fn new(session: &'a mut PivSession<C>) -> Self {
        Self { session }
    }

    pub(super) fn stored_management_key(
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

    pub(super) fn prepare(&mut self, bytes: &[u8]) -> Result<PivmanData, PivError> {
        let public = piv_util::get_pivman_data(self.session).map_err(|_| PivError::Storage)?;
        let protected = Zeroizing::new(
            piv_util::get_pivman_protected_data(self.session).map_err(|_| PivError::Storage)?,
        );
        PivmanData::encode(public, &protected, bytes)
    }

    // Store and verify the random key before activating it. YubiKit's combined
    // setter activates first, which risks losing the only copy on disconnect.
    pub(super) fn store_key(&mut self, data: &PivmanData, bytes: &[u8]) -> Result<(), PivError> {
        self.session
            .put_object(ObjectId::Printed, Some(&data.payload))?;
        let saved = Zeroizing::new(piv_util::get_pivman_protected_data(self.session)?);
        if !saved
            .iter()
            .any(|(tag, value)| *tag == piv_util::TAG_PIVMAN_KEY && value.as_slice() == bytes)
        {
            return Err(PivError::Storage);
        }

        Ok(())
    }

    pub(super) fn publish(&mut self, data: &PivmanData) -> Result<(), PivError> {
        self.session
            .put_object_raw(Self::ADMIN_DATA, Some(&data.admin))?;
        if !piv_util::has_stored_key(&piv_util::get_pivman_data(self.session)?) {
            return Err(PivError::Storage);
        }

        Ok(())
    }
}
