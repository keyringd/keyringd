use ecdsa::signature::hazmat::PrehashSigner;

pub(super) enum SlotKey {
    P256(p256::ecdsa::SigningKey),
    P384(p384::ecdsa::SigningKey),
}

impl SlotKey {
    pub fn generate(algorithm: u8) -> Option<Self> {
        match algorithm {
            0x11 => Some(Self::P256(
                p256::ecdsa::SigningKey::from_slice(&Self::random::<32>()?).ok()?,
            )),
            0x14 => Some(Self::P384(
                p384::ecdsa::SigningKey::from_slice(&Self::random::<48>()?).ok()?,
            )),
            _ => None,
        }
    }
    fn random<const N: usize>() -> Option<[u8; N]> {
        let mut bytes = [0; N];
        getrandom::fill(&mut bytes).ok()?;
        Some(bytes)
    }
    pub fn algorithm(&self) -> u8 {
        match self {
            Self::P256(_) => 0x11,
            Self::P384(_) => 0x14,
        }
    }
    pub fn point(&self) -> Vec<u8> {
        match self {
            Self::P256(k) => k.verifying_key().to_sec1_point(false).as_bytes().to_vec(),
            Self::P384(k) => k.verifying_key().to_sec1_point(false).as_bytes().to_vec(),
        }
    }
    pub fn sign(&self, digest: &[u8]) -> Option<Vec<u8>> {
        match self {
            Self::P256(k) => {
                let sig: p256::ecdsa::Signature = k.sign_prehash(digest).ok()?;
                Some(sig.to_der().as_bytes().to_vec())
            }
            Self::P384(k) => {
                let sig: p384::ecdsa::Signature = k.sign_prehash(digest).ok()?;
                Some(sig.to_der().as_bytes().to_vec())
            }
        }
    }
}
