#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SshEllipticCurve {
    NistP256,
    NistP384,
}

impl SshEllipticCurve {
    pub fn as_bytes(self) -> &'static [u8] {
        match self {
            Self::NistP256 => b"nistp256",
            Self::NistP384 => b"nistp384",
        }
    }

    pub(crate) fn from_bytes(value: &[u8]) -> Option<Self> {
        match value {
            b"nistp256" => Some(Self::NistP256),
            b"nistp384" => Some(Self::NistP384),
            _ => None,
        }
    }
}
