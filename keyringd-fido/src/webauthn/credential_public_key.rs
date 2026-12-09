use std::collections::BTreeMap;

use spki::der::{Encode, asn1::BitStringRef};
use spki::{AlgorithmIdentifier, ObjectIdentifier, SubjectPublicKeyInfo};

use crate::codec::CborItem as Value;

#[cfg(test)]
use super::CoseEllipticCurve;
use super::{CoseAlgorithmIdentifier, Ec2CredentialPublicKey, UnknownCredentialPublicKey};
use crate::codec::CborCodec;
use crate::{EncodedCborValue, ProtocolError};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CredentialPublicKey {
    Ec2(Ec2CredentialPublicKey),
    Unknown(UnknownCredentialPublicKey),
}

impl CredentialPublicKey {
    pub fn from_cbor_bytes(encoded: &[u8]) -> Result<Self, ProtocolError> {
        let value = CborCodec::decode(encoded)?;
        let Value::Map(entries) = &value else {
            return Err(unexpected("credentialPublicKey", "a COSE_Key map"));
        };
        let mut fields = BTreeMap::new();
        for (key, value) in entries.iter().cloned() {
            let key = integer(key, "COSE key label")?;
            if fields.insert(key, value).is_some() {
                return Err(ProtocolError::DuplicateValue {
                    field: "COSE key label",
                });
            }
        }
        let key_type = integer(
            fields
                .get(&1)
                .cloned()
                .ok_or(ProtocolError::MissingField("COSE key type"))?,
            "COSE key type",
        )?;
        let algorithm = CoseAlgorithmIdentifier::new(
            i32::try_from(integer(
                fields
                    .get(&3)
                    .cloned()
                    .ok_or(ProtocolError::MissingField("COSE algorithm"))?,
                "COSE algorithm",
            )?)
            .map_err(|_| unexpected("COSE algorithm", "a WebIDL long"))?,
        );
        if key_type == 2 {
            fields.remove(&1);
            Ok(Self::Ec2(Ec2CredentialPublicKey::from_cbor_fields(fields)?))
        } else {
            Ok(Self::Unknown(UnknownCredentialPublicKey::new(
                key_type,
                algorithm,
                EncodedCborValue::from_value(value)?,
            )))
        }
    }

    pub fn to_cbor_bytes(&self) -> Result<Vec<u8>, ProtocolError> {
        match self {
            Self::Ec2(key) => Ok(CborCodec::encode(Value::Map(key.to_cbor_entries()?))?),
            Self::Unknown(key) => Ok(key.encoded().as_bytes().to_vec()),
        }
    }

    pub const fn algorithm(&self) -> CoseAlgorithmIdentifier {
        match self {
            Self::Ec2(key) => key.algorithm(),
            Self::Unknown(key) => key.algorithm(),
        }
    }

    pub fn ecdsa_sec1_public_key(&self) -> Result<Vec<u8>, ProtocolError> {
        let Self::Ec2(key) = self else {
            return Err(unexpected(
                "credentialPublicKey",
                "a supported ECDSA EC2 key",
            ));
        };
        let curve = key
            .algorithm()
            .ecdsa_curve()
            .filter(|curve| *curve == key.curve())
            .ok_or_else(|| unexpected("credentialPublicKey", "a supported ECDSA EC2 key"))?;
        let coordinate_len = curve
            .coordinate_len()
            .expect("supported ECDSA curves have a coordinate length");
        if key.x().len() != coordinate_len || key.y().len() != coordinate_len {
            return Err(ProtocolError::InvalidLength {
                field: "EC2 coordinate",
                expected: coordinate_len,
                actual: key.x().len().min(key.y().len()),
            });
        }
        let mut point = Vec::with_capacity(1 + coordinate_len * 2);
        point.push(4);
        point.extend_from_slice(key.x());
        point.extend_from_slice(key.y());
        Ok(point)
    }

    pub(crate) fn to_spki_der(&self) -> Result<Option<Vec<u8>>, ProtocolError> {
        let Self::Ec2(key) = self else {
            return Ok(None);
        };
        let Some(curve) = key
            .algorithm()
            .ecdsa_curve()
            .filter(|curve| *curve == key.curve())
        else {
            return Ok(None);
        };
        let point = self.ecdsa_sec1_public_key()?;
        let spki = SubjectPublicKeyInfo {
            algorithm: AlgorithmIdentifier {
                // id-ecPublicKey with the COSE key's named curve.
                oid: ObjectIdentifier::new_unwrap("1.2.840.10045.2.1"),
                parameters: curve.spki_oid(),
            },
            subject_public_key: BitStringRef::from_bytes(&point)?,
        };
        Ok(Some(spki.to_der()?))
    }

    pub fn es256_sec1_public_key(&self) -> Result<[u8; 65], ProtocolError> {
        if self.algorithm() != CoseAlgorithmIdentifier::ES256 {
            return Err(unexpected("credentialPublicKey", "an ES256 EC2 key"));
        }
        self.ecdsa_sec1_public_key()?
            .try_into()
            .map_err(|_| unexpected("credentialPublicKey", "an ES256 EC2 key"))
    }

    pub fn from_es256_sec1_public_key(key: &[u8; 65]) -> Result<Self, ProtocolError> {
        Self::from_ecdsa_sec1_public_key(CoseAlgorithmIdentifier::ES256, key)
    }

    pub fn from_ecdsa_sec1_public_key(
        algorithm: CoseAlgorithmIdentifier,
        key: &[u8],
    ) -> Result<Self, ProtocolError> {
        let curve = algorithm
            .ecdsa_curve()
            .ok_or_else(|| unexpected("credentialPublicKey", "a supported ECDSA algorithm"))?;
        let coordinate_len = curve
            .coordinate_len()
            .expect("supported ECDSA curves have a coordinate length");
        let expected_len = 1 + coordinate_len * 2;
        if key.len() != expected_len {
            return Err(ProtocolError::InvalidLength {
                field: "EC2 SEC1 public key",
                expected: expected_len,
                actual: key.len(),
            });
        }
        if key[0] != 4 {
            return Err(unexpected(
                "credentialPublicKey",
                "an uncompressed ECDSA SEC1 public key",
            ));
        }
        Ok(Self::Ec2(Ec2CredentialPublicKey::new(
            algorithm,
            curve,
            key[1..1 + coordinate_len].to_vec(),
            key[1 + coordinate_len..].to_vec(),
        )))
    }
}

fn integer(value: Value, field: &'static str) -> Result<i64, ProtocolError> {
    match value {
        Value::Unsigned(value) => {
            i64::try_from(value).map_err(|_| unexpected(field, "an integer representable as i64"))
        }
        Value::Negative(value) => {
            i64::try_from(value).map_err(|_| unexpected(field, "a signed 64-bit integer"))
        }
        _ => Err(unexpected(field, "an integer")),
    }
}

fn unexpected(field: &'static str, expected: &'static str) -> ProtocolError {
    ProtocolError::UnexpectedType { field, expected }
}

#[cfg(test)]
mod tests {
    use super::*;

    keyringd_testkit::scenario! {
        group "CredentialPublicKey::from_cbor_bytes" {
            case "Preserve unknown algorithms with typed EC2 keys" {
                why "A structurally valid EC2 COSE key can use an algorithm added after this crate; retaining its identifier keeps decoding lossless without implying verification support."
                spec "https://www.w3.org/TR/webauthn-3/#sctn-attested-credential-data"
                spec "https://www.rfc-editor.org/rfc/rfc9052.html#section-7"
                given "Prepare an EC2 Credential Public Key with an unknown Algorithm identifier" {
                    let key = CredentialPublicKey::Ec2(Ec2CredentialPublicKey::new(
                        CoseAlgorithmIdentifier::new(-999),
                        CoseEllipticCurve::P256,
                        vec![0x11; 32],
                        vec![0x22; 32],
                    ));
                }
                when "Encode the key to CBOR and then decode" {
                    let decoded = CredentialPublicKey::from_cbor_bytes(&key.to_cbor_bytes().unwrap()).unwrap();
                }
                then "The original typed key including unknown Algorithm is restored" {
                    assert_eq!(decoded, key);
                }
            }
            case "Keep unknown key types as regular CBORs" {
                why "Unknown COSE key types must remain available as canonical bytes so a newer key representation does not make the surrounding WebAuthn object undecodable."
                spec "https://www.w3.org/TR/webauthn-3/#sctn-attested-credential-data"
                spec "https://www.rfc-editor.org/rfc/rfc9052.html#section-7"
                given "Prepare CBORCODEC, VALUE" {
                    let encoded = CborCodec::encode(Value::Map(vec![
                        (Value::integer(1), Value::integer(999)),
                        (Value::integer(3), Value::integer(-999)),
                        (Value::integer(-1), Value::TextString("future".to_owned())),
                    ]))
                    .unwrap();
                }
                when "Call CredentialPublicKey::from_cbor_bytes" {
                    let key = CredentialPublicKey::from_cbor_bytes(&encoded).unwrap();
                }
                then "Keep unknown key types as regular CBORs" {
                    assert!(matches!(&key, CredentialPublicKey::Unknown(value) if value.key_type() == 999));
                    assert_eq!(key.to_cbor_bytes().unwrap(), encoded);
                }
            }
        }
    }
}
