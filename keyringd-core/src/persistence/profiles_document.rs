use serde::{Deserialize, Serialize};

use super::{ProfileSaveError, ProfileValidationError};
use crate::model::Profile;

pub const PROFILES_SCHEMA_VERSION: u32 = 2;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfilesDocument {
    pub schema_version: u32,
    pub profiles: Vec<Profile>,
}

impl Default for ProfilesDocument {
    fn default() -> Self {
        Self {
            schema_version: PROFILES_SCHEMA_VERSION,
            profiles: Vec::new(),
        }
    }
}

impl ProfilesDocument {
    pub fn from_json(value: &[u8]) -> std::io::Result<Self> {
        Self::decode(value).map(|(document, _)| document)
    }

    pub(super) fn decode(value: &[u8]) -> std::io::Result<(Self, u32)> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Header {
            schema_version: u32,
        }

        let Header { schema_version } = serde_json::from_slice(value).map_err(invalid_data)?;
        let document: Self = match schema_version {
            1 => Self::from_v1(value)?,
            PROFILES_SCHEMA_VERSION => serde_json::from_slice(value).map_err(invalid_data)?,
            other => {
                return Err(invalid_data(
                    ProfileValidationError::UnsupportedSchemaVersion(other),
                ));
            }
        };
        document.validate().map_err(invalid_data)?;
        Ok((document, schema_version))
    }

    fn from_v1(value: &[u8]) -> std::io::Result<Self> {
        use crate::model::{ProfileId, device_key::DeviceKey, roaming_key::RoamingKey};

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct ProfileV1 {
            id: ProfileId,
            display_name: String,
            enabled: bool,
            device_key: DeviceKey,
            passkey: crate::model::roaming_key::Passkey,
        }

        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct DocumentV1 {
            #[serde(rename = "schemaVersion")]
            _version: u32,
            profiles: Vec<ProfileV1>,
        }

        let old: DocumentV1 = serde_json::from_slice(value).map_err(invalid_data)?;
        let profiles = old
            .profiles
            .into_iter()
            .map(|record| {
                Profile::new(
                    record.id,
                    record.display_name,
                    record.enabled,
                    record.device_key,
                    RoamingKey::Passkey(record.passkey),
                )
                .map_err(invalid_data)
            })
            .collect::<std::io::Result<_>>()?;
        Ok(Self {
            schema_version: PROFILES_SCHEMA_VERSION,
            profiles,
        })
    }

    pub fn to_json(&self) -> Result<Vec<u8>, ProfileSaveError> {
        self.validate()?;
        Ok(serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?)
    }

    pub fn validate(&self) -> Result<(), ProfileValidationError> {
        if self.schema_version != PROFILES_SCHEMA_VERSION {
            return Err(ProfileValidationError::UnsupportedSchemaVersion(
                self.schema_version,
            ));
        }
        let mut ids = std::collections::HashSet::new();
        for profile in &self.profiles {
            profile
                .validate()
                .map_err(ProfileValidationError::InvalidProfile)?;
            if !ids.insert(profile.id()) {
                return Err(ProfileValidationError::DuplicateId);
            }
        }
        Ok(())
    }
}

fn invalid_data(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, error)
}

#[cfg(test)]
mod tests {
    use super::*;

    keyringd_testkit::scenario! {
        group "ProfilesDocument::from_json" {
            case "Json conversion rejects malformed data and unsupported schema versions" {
                verify "fail deserialization or validation for invalid documents and unknown schema versions" {
                    for value in [
                        b"not JSON".as_slice(),
                        br#"{"schemaVersion":0,"profiles":[]}"#,
                    ] {
                        let error = ProfilesDocument::from_json(value).err().unwrap();
                        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
                    }
                    let document = ProfilesDocument {
                        schema_version: 0,
                        ..ProfilesDocument::default()
                    };
                    assert!(matches!(document.to_json(), Err(ProfileSaveError::InvalidDocument(
                        ProfileValidationError::UnsupportedSchemaVersion(0)
                    ))));
                }
            }
        }
    }
}
