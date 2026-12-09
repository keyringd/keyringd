use super::SshEllipticCurve;

/// Algorithm identifier carried by a public-key or certificate blob.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SshKeyAlgorithm {
    EcdsaSha2NistP256,
    EcdsaSha2NistP256Certificate,
    EcdsaSha2NistP384,
    EcdsaSha2NistP384Certificate,
    SkEcdsaSha2NistP256,
    SkEcdsaSha2NistP256Certificate,
    SkEcdsaSha2NistP384,
    SkEcdsaSha2NistP384Certificate,
    Unsupported(String),
}

impl SshKeyAlgorithm {
    pub fn decode(name: &[u8]) -> Result<Self, std::str::Utf8Error> {
        let name = std::str::from_utf8(name)?;
        Ok(match name {
            "ecdsa-sha2-nistp256" => Self::EcdsaSha2NistP256,
            "ecdsa-sha2-nistp256-cert-v01@openssh.com" => Self::EcdsaSha2NistP256Certificate,
            "ecdsa-sha2-nistp384" => Self::EcdsaSha2NistP384,
            "ecdsa-sha2-nistp384-cert-v01@openssh.com" => Self::EcdsaSha2NistP384Certificate,
            "sk-ecdsa-sha2-nistp256-cert-v01@openssh.com" => Self::SkEcdsaSha2NistP256Certificate,
            "sk-ecdsa-sha2-nistp256@openssh.com" => Self::SkEcdsaSha2NistP256,
            "sk-ecdsa-sha2-nistp384-cert-v01@openssh.com" => Self::SkEcdsaSha2NistP384Certificate,
            "sk-ecdsa-sha2-nistp384@openssh.com" => Self::SkEcdsaSha2NistP384,
            name => Self::Unsupported(name.to_owned()),
        })
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::EcdsaSha2NistP256 => "ecdsa-sha2-nistp256",
            Self::EcdsaSha2NistP256Certificate => "ecdsa-sha2-nistp256-cert-v01@openssh.com",
            Self::EcdsaSha2NistP384 => "ecdsa-sha2-nistp384",
            Self::EcdsaSha2NistP384Certificate => "ecdsa-sha2-nistp384-cert-v01@openssh.com",
            Self::SkEcdsaSha2NistP256Certificate => "sk-ecdsa-sha2-nistp256-cert-v01@openssh.com",
            Self::SkEcdsaSha2NistP256 => "sk-ecdsa-sha2-nistp256@openssh.com",
            Self::SkEcdsaSha2NistP384Certificate => "sk-ecdsa-sha2-nistp384-cert-v01@openssh.com",
            Self::SkEcdsaSha2NistP384 => "sk-ecdsa-sha2-nistp384@openssh.com",
            Self::Unsupported(name) => name,
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.as_str().as_bytes()
    }

    pub(crate) fn curve(&self) -> Option<SshEllipticCurve> {
        match self {
            Self::EcdsaSha2NistP256
            | Self::EcdsaSha2NistP256Certificate
            | Self::SkEcdsaSha2NistP256
            | Self::SkEcdsaSha2NistP256Certificate => Some(SshEllipticCurve::NistP256),
            Self::EcdsaSha2NistP384
            | Self::EcdsaSha2NistP384Certificate
            | Self::SkEcdsaSha2NistP384
            | Self::SkEcdsaSha2NistP384Certificate => Some(SshEllipticCurve::NistP384),
            Self::Unsupported(_) => None,
        }
    }

    pub(crate) fn ecdsa_public_key(curve: SshEllipticCurve) -> Self {
        match curve {
            SshEllipticCurve::NistP256 => Self::EcdsaSha2NistP256,
            SshEllipticCurve::NistP384 => Self::EcdsaSha2NistP384,
        }
    }

    pub(crate) fn sk_ecdsa_public_key(curve: SshEllipticCurve) -> Option<Self> {
        match curve {
            SshEllipticCurve::NistP256 => Some(Self::SkEcdsaSha2NistP256),
            SshEllipticCurve::NistP384 => Some(Self::SkEcdsaSha2NistP384),
        }
    }

    pub(crate) fn ecdsa_certificate(curve: SshEllipticCurve) -> Self {
        match curve {
            SshEllipticCurve::NistP256 => Self::EcdsaSha2NistP256Certificate,
            SshEllipticCurve::NistP384 => Self::EcdsaSha2NistP384Certificate,
        }
    }

    pub(crate) fn sk_ecdsa_certificate(curve: SshEllipticCurve) -> Option<Self> {
        match curve {
            SshEllipticCurve::NistP256 => Some(Self::SkEcdsaSha2NistP256Certificate),
            SshEllipticCurve::NistP384 => Some(Self::SkEcdsaSha2NistP384Certificate),
        }
    }

    pub(crate) fn is_ecdsa_public_key(&self) -> bool {
        matches!(self, Self::EcdsaSha2NistP256 | Self::EcdsaSha2NistP384)
    }

    pub(crate) fn is_sk_ecdsa_public_key(&self) -> bool {
        matches!(self, Self::SkEcdsaSha2NistP256 | Self::SkEcdsaSha2NistP384)
    }

    pub(crate) fn is_ecdsa_certificate(&self) -> bool {
        matches!(
            self,
            Self::EcdsaSha2NistP256Certificate | Self::EcdsaSha2NistP384Certificate
        )
    }

    pub(crate) fn is_sk_ecdsa_certificate(&self) -> bool {
        matches!(
            self,
            Self::SkEcdsaSha2NistP256Certificate | Self::SkEcdsaSha2NistP384Certificate
        )
    }
}

impl std::fmt::Display for SshKeyAlgorithm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}
