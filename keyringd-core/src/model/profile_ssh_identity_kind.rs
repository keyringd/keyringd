use super::{
    Profile,
    ssh_trust::{
        SshCertificateAuthorityTrustEntry, SshDeviceKeyTrustEntry, SshRoamingKeyTrustEntry,
    },
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProfileSshIdentityKind {
    DeviceCertificate,
    DeviceKey,
    RoamingKey,
}

impl ProfileSshIdentityKind {
    pub const ALL: [Self; 3] = [Self::DeviceCertificate, Self::DeviceKey, Self::RoamingKey];

    pub(crate) fn display_name(self, profile: &Profile) -> &'static str {
        match self {
            Self::DeviceCertificate => "Device Certificate",
            Self::DeviceKey => "Device Key",
            Self::RoamingKey => match profile.roaming_key() {
                super::roaming_key::RoamingKey::Passkey(_) => "Passkey",
                super::roaming_key::RoamingKey::Piv(_) => "YubiKey PIV",
            },
        }
    }

    pub fn trust_entry(self, profile: &Profile) -> String {
        match self {
            Self::DeviceCertificate => {
                SshCertificateAuthorityTrustEntry::from_profile(profile).to_string()
            }
            Self::DeviceKey => SshDeviceKeyTrustEntry::from_profile(profile).to_string(),
            Self::RoamingKey => SshRoamingKeyTrustEntry::from_profile(profile).to_string(),
        }
    }
}
