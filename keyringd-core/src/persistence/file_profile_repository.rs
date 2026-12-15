use std::sync::Arc;

use super::{AtomicFileStorage, ProfileRepository, ProfileSaveError, ProfilesDocument};
use crate::model::Profile;

pub struct FileProfileRepository {
    file: Arc<dyn AtomicFileStorage>,
}

impl FileProfileRepository {
    pub fn new(file: Arc<dyn AtomicFileStorage>) -> Self {
        Self { file }
    }
}

impl ProfileRepository for FileProfileRepository {
    fn load(&self) -> std::io::Result<Vec<Profile>> {
        match self.file.read()? {
            Some(value) => {
                let (document, stored_version) = ProfilesDocument::decode(&value)?;
                if stored_version != document.schema_version {
                    self.save(&document).map_err(std::io::Error::other)?;
                }
                Ok(document.profiles)
            }
            None => Ok(Vec::new()),
        }
    }

    fn save(&self, document: &ProfilesDocument) -> Result<(), ProfileSaveError> {
        self.file.replace(&document.to_json()?).map_err(Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::{FileSaveError, MockAtomicFileStorage};
    use crate::test_support::ModelProfileFixture;

    fn legacy_document() -> (serde_json::Value, ProfilesDocument) {
        let mut profile = ModelProfileFixture::default().build();
        profile.set_enabled(false);
        let document = ProfilesDocument {
            profiles: vec![profile],
            ..ProfilesDocument::default()
        };
        let mut legacy = serde_json::to_value(&document).unwrap();
        legacy["schemaVersion"] = 1.into();
        let record = legacy["profiles"][0].as_object_mut().unwrap();
        let mut key = record.remove("roamingKey").unwrap();
        assert_eq!(
            key.as_object_mut().unwrap().remove("type").unwrap(),
            "passkey"
        );
        record.insert("passkey".into(), key);
        (legacy, document)
    }

    #[test]
    fn v2_requires_a_known_roaming_key_type() {
        let (_, doc) = legacy_document();
        let mut json = serde_json::to_value(doc).unwrap();
        json["profiles"][0]["roamingKey"]
            .as_object_mut()
            .unwrap()
            .remove("type");
        assert!(ProfilesDocument::decode(&serde_json::to_vec(&json).unwrap()).is_err());
        json["profiles"][0]["roamingKey"]["type"] = "unknown".into();
        assert!(ProfilesDocument::decode(&serde_json::to_vec(&json).unwrap()).is_err());
    }
    #[test]
    fn load_migrates_v1_once_without_changing_key_material() {
        let (legacy, document) = legacy_document();
        let expected = document.to_json().unwrap();
        let mut file = MockAtomicFileStorage::new();
        file.expect_read()
            .times(1)
            .return_once(move || Ok(Some(legacy.to_string().into_bytes())));
        file.expect_read().times(1).return_once({
            let expected = expected.clone();
            move || Ok(Some(expected))
        });
        file.expect_replace().times(1).return_once(move |bytes| {
            assert_eq!(bytes, expected);
            Ok(())
        });
        let repository = FileProfileRepository::new(Arc::new(file));
        for _ in 0..2 {
            let profiles = repository.load().unwrap();
            assert_eq!(
                serde_json::to_value(profiles).unwrap(),
                serde_json::to_value(&document.profiles).unwrap()
            );
        }
    }

    #[test]
    fn load_does_not_rewrite_ambiguous_or_invalid_legacy_documents() {
        let (legacy, _) = legacy_document();
        let mut ambiguous = legacy.clone();
        ambiguous["profiles"][0]["roamingKey"] = legacy["profiles"][0]["passkey"].clone();
        let mut duplicate = legacy.clone();
        duplicate["profiles"]
            .as_array_mut()
            .unwrap()
            .push(legacy["profiles"][0].clone());
        let mut wrong_version = legacy;
        wrong_version["schemaVersion"] = 2.into();
        for invalid in [ambiguous, duplicate, wrong_version] {
            let mut file = MockAtomicFileStorage::new();
            file.expect_read()
                .return_once(move || Ok(Some(invalid.to_string().into_bytes())));
            file.expect_replace().never();
            let repository = FileProfileRepository::new(Arc::new(file));
            assert_eq!(
                repository.load().err().unwrap().kind(),
                std::io::ErrorKind::InvalidData
            );
        }
    }

    #[test]
    fn load_reports_a_failed_migration_write() {
        let (legacy, _) = legacy_document();
        let mut file = MockAtomicFileStorage::new();
        file.expect_read()
            .return_once(move || Ok(Some(legacy.to_string().into_bytes())));
        file.expect_replace().times(1).return_once(|_| {
            Err(FileSaveError::BeforeReplace(
                std::io::ErrorKind::PermissionDenied.into(),
            ))
        });
        let repository = FileProfileRepository::new(Arc::new(file));
        assert!(repository.load().is_err());
    }

    #[test]
    fn missing_file_is_empty_but_read_errors_are_reported() {
        let mut file = MockAtomicFileStorage::new();
        file.expect_read().times(1).returning(|| Ok(None));
        let repository = FileProfileRepository::new(Arc::new(file));
        assert!(repository.load().unwrap().is_empty());

        let mut file = MockAtomicFileStorage::new();
        file.expect_read()
            .times(1)
            .returning(|| Err(std::io::ErrorKind::PermissionDenied.into()));
        let repository = FileProfileRepository::new(Arc::new(file));
        assert_eq!(
            repository.load().err().unwrap().kind(),
            std::io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn corrupt_documents_are_reported_without_writing() {
        for bytes in [
            b"not JSON".to_vec(),
            br#"{"schemaVersion":0,"profiles":[]}"#.to_vec(),
        ] {
            let mut file = MockAtomicFileStorage::new();
            file.expect_read().times(1).return_once(|| Ok(Some(bytes)));
            file.expect_replace().never();
            let repository = FileProfileRepository::new(Arc::new(file));
            assert_eq!(
                repository.load().err().unwrap().kind(),
                std::io::ErrorKind::InvalidData
            );
        }
    }

    #[test]
    fn invalid_documents_are_rejected_before_file_io() {
        let mut file = MockAtomicFileStorage::new();
        file.expect_replace().never();
        let repository = FileProfileRepository::new(Arc::new(file));
        let document = ProfilesDocument {
            schema_version: 0,
            ..ProfilesDocument::default()
        };
        assert!(matches!(
            repository.save(&document),
            Err(ProfileSaveError::InvalidDocument(_))
        ));
    }

    #[test]
    fn preserves_the_file_replacement_failure_stage() {
        for replaced in [false, true] {
            let mut file = MockAtomicFileStorage::new();
            file.expect_replace()
                .times(1)
                .withf(|bytes| {
                    ProfilesDocument::from_json(bytes)
                        .is_ok_and(|document| document.profiles.is_empty())
                })
                .return_once(move |_| {
                    let error = std::io::Error::other("save failed");
                    Err(if replaced {
                        FileSaveError::AfterReplace(error)
                    } else {
                        FileSaveError::BeforeReplace(error)
                    })
                });
            let repository = FileProfileRepository::new(Arc::new(file));
            let error = repository.save(&ProfilesDocument::default()).unwrap_err();
            assert!(matches!(
                (replaced, error),
                (true, ProfileSaveError::AfterReplace(_))
                    | (false, ProfileSaveError::BeforeReplace(_))
            ));
        }
    }
}
