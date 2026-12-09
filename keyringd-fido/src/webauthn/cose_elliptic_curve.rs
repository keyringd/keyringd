#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct CoseEllipticCurve(i64);

impl CoseEllipticCurve {
    pub const P256: Self = Self(1);
    pub const P384: Self = Self(2);

    pub const fn new(value: i64) -> Self {
        Self(value)
    }

    pub const fn value(self) -> i64 {
        self.0
    }

    pub(crate) const fn coordinate_len(self) -> Option<usize> {
        match self {
            Self::P256 => Some(32),
            Self::P384 => Some(48),
            _ => None,
        }
    }

    pub(crate) fn spki_oid(self) -> Option<spki::ObjectIdentifier> {
        match self {
            Self::P256 => Some(spki::ObjectIdentifier::new_unwrap("1.2.840.10045.3.1.7")),
            Self::P384 => Some(spki::ObjectIdentifier::new_unwrap("1.3.132.0.34")),
            _ => None,
        }
    }
}
