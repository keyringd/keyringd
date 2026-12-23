use crate::PivError;
use yubikit::{
    __internal::tlv::{tlv_append, tlv_encode},
    piv_util,
};
use zeroize::Zeroizing;

/// Encoded PIVMAN objects prepared before changing any credentials.
pub(super) struct PivmanData {
    pub(super) admin: Vec<u8>,
    pub(super) payload: Zeroizing<Vec<u8>>,
}

impl PivmanData {
    const FLAGS: u32 = 0x81;
    const PROTECTED: u8 = 0x02;

    pub(super) fn encode(
        mut public: Vec<(u32, Vec<u8>)>,
        protected: &[(u32, Vec<u8>)],
        bytes: &[u8],
    ) -> Result<Self, PivError> {
        if protected
            .iter()
            .any(|(tag, _)| *tag == piv_util::TAG_PIVMAN_KEY)
        {
            return Err(PivError::Storage);
        }
        if let Some((_, flags)) = public.iter_mut().rfind(|(tag, _)| *tag == Self::FLAGS) {
            *flags.first_mut().ok_or(PivError::Storage)? |= Self::PROTECTED;
        } else {
            public.push((Self::FLAGS, vec![Self::PROTECTED]));
        }
        let mut admin = Vec::new();
        for (tag, value) in public {
            tlv_append(&mut admin, tag, &value);
        }
        let mut inner = Zeroizing::new(Vec::new());
        for (tag, value) in protected {
            tlv_append(&mut inner, *tag, value);
        }
        tlv_append(&mut inner, piv_util::TAG_PIVMAN_KEY, bytes);
        let payload = Zeroizing::new(tlv_encode(0x88, &inner));

        Ok(Self {
            admin: tlv_encode(0x80, &admin),
            payload,
        })
    }
}
