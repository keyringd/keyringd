use crate::PivError;
use yubikit::{
    __internal::tlv::{tlv_append, tlv_encode},
    piv::{ManagementKey, ManagementKeyType},
    piv_util,
};
use zeroize::Zeroizing;

/// Both objects in Yubico's PIV Manager (PIVMAN) format, encoded before
/// changing any credentials on the YubiKey.
pub(super) struct ManagementKeyUpdate {
    /// Constructed from the same bytes as the protected payload.
    pub(super) management_key: ManagementKey,
    /// Public metadata indicating that the management key is stored under PIN protection.
    pub(super) admin_data: Vec<u8>,
    /// Contents of the PIN-protected object, including the management key itself.
    pub(super) protected_data: Zeroizing<Vec<u8>>,
}

impl ManagementKeyUpdate {
    const FLAGS: u32 = 0x81;
    const PROTECTED: u8 = 0x02;

    pub(super) fn encode(
        mut public: Vec<(u32, Vec<u8>)>,
        protected: &[(u32, Vec<u8>)],
        algorithm: ManagementKeyType,
        bytes: &[u8],
    ) -> Result<Self, PivError> {
        if protected
            .iter()
            .any(|(tag, _)| *tag == piv_util::TAG_PIVMAN_KEY)
        {
            return Err(PivError::Storage("PIVMAN key already present".into()));
        }
        if let Some((_, flags)) = public.iter_mut().rfind(|(tag, _)| *tag == Self::FLAGS) {
            *flags
                .first_mut()
                .ok_or_else(|| PivError::Storage("missing PIVMAN flags".into()))? |=
                Self::PROTECTED;
        } else {
            public.push((Self::FLAGS, vec![Self::PROTECTED]));
        }
        let mut admin_data = Vec::new();
        for (tag, value) in public {
            tlv_append(&mut admin_data, tag, &value);
        }
        let mut inner = Zeroizing::new(Vec::new());
        for (tag, value) in protected {
            tlv_append(&mut inner, *tag, value);
        }
        tlv_append(&mut inner, piv_util::TAG_PIVMAN_KEY, bytes);
        let protected_data = Zeroizing::new(tlv_encode(0x88, &inner));

        Ok(Self {
            management_key: ManagementKey::new(algorithm, bytes)?,
            admin_data: tlv_encode(0x80, &admin_data),
            protected_data,
        })
    }
}
