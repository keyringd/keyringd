use crate::{PivKeyAlgorithm, PivPublicKey, PivSignature};
use anyhow::{Context, Result, ensure};
use std::time::Duration;
use x509_cert::{
    Certificate, SubjectPublicKeyInfo, TbsCertificate, Version,
    builder::{self, Builder, CertificateBuilder, profile::BuilderProfile},
    der::{Decode, Encode},
    ext::{
        Extension, ToExtension,
        pkix::{BasicConstraints, KeyUsage, KeyUsages, SubjectKeyIdentifier},
    },
    name::Name,
    serial_number::SerialNumber,
    spki::SubjectPublicKeyInfoRef,
    time::Validity,
};

use yubikit::{
    piv::{PivSignature as YubiKitPivSignature, PivSigner},
    smartcard::SmartCardConnection,
};

/// Rules for Keyringd's self-signed PIV slot certificates.
pub(super) struct KeyringdCertificateProfile(Name);

impl BuilderProfile for KeyringdCertificateProfile {
    fn get_issuer(&self, subject: &Name) -> Name {
        subject.clone()
    }
    fn get_subject(&self) -> Name {
        self.0.clone()
    }
    fn build_extensions(
        &self,
        spki: SubjectPublicKeyInfoRef<'_>,
        _: SubjectPublicKeyInfoRef<'_>,
        tbs: &TbsCertificate,
    ) -> builder::Result<Vec<Extension>> {
        let subject = tbs.subject();
        Ok(vec![
            BasicConstraints {
                ca: false,
                path_len_constraint: None,
            }
            .to_extension(subject, &[])?,
            KeyUsage(KeyUsages::DigitalSignature.into()).to_extension(subject, &[])?,
            SubjectKeyIdentifier::try_from(spki)?.to_extension(subject, &[])?,
        ])
    }
}
impl KeyringdCertificateProfile {
    pub(super) fn issue<C: SmartCardConnection>(
        spki: &[u8],
        signer: &PivSigner<'_, C>,
    ) -> Result<Vec<u8>> {
        let cert = Self::builder(spki)?.build::<_, YubiKitPivSignature>(signer)?;
        Ok(cert.to_der()?)
    }

    pub(super) fn verify(spki: &[u8], der: &[u8]) -> Result<(PivPublicKey, std::time::SystemTime)> {
        let cert = Certificate::from_der(der)?;
        let body = cert.tbs_certificate();
        ensure!(
            body.version() == Version::V3,
            "expected an X.509 v3 certificate"
        );
        ensure!(
            body.subject() == &Self::name(body.validity())? && body.issuer() == body.subject(),
            "foreign certificate"
        );
        ensure!(
            body.subject_public_key_info().to_der()? == spki,
            "certificate does not match slot"
        );
        let point = body
            .subject_public_key_info()
            .subject_public_key
            .raw_bytes();
        let key = PivPublicKey::new(point.to_vec()).map_err(anyhow::Error::msg)?;
        let expected_oid = match key.algorithm() {
            PivKeyAlgorithm::EccP256 => "1.2.840.10045.4.3.2",
            PivKeyAlgorithm::EccP384 => "1.2.840.10045.4.3.3",
        };
        ensure!(
            cert.signature_algorithm().oid.to_string() == expected_oid
                && cert.signature_algorithm().parameters.is_none(),
            "unexpected ECDSA algorithm"
        );
        let signature = cert
            .signature()
            .as_bytes()
            .context("invalid certificate signature encoding")?;
        ensure!(
            cert.signature_algorithm() == body.signature(),
            "inconsistent signature algorithm"
        );
        let signature = PivSignature::from_der(key.algorithm(), signature)?;
        key.verify(&body.to_der()?, &signature)?;
        Ok((key, body.validity().not_before.to_system_time()))
    }

    pub(super) fn builder(spki: &[u8]) -> Result<CertificateBuilder<Self>> {
        let validity = Validity::from_now(Duration::from_secs(100 * 365 * 86400))?;
        let mut serial = [0; 16];
        getrandom::fill(&mut serial)?;
        Ok(CertificateBuilder::new(
            Self(Self::name(&validity)?),
            SerialNumber::new(&serial)?,
            validity,
            SubjectPublicKeyInfo::from_der(spki)?,
        )?)
    }

    fn name(validity: &Validity) -> Result<Name> {
        let created = validity.not_before.to_date_time();
        Ok(format!("CN=Keyringd SSH {created},O=Keyringd").parse()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use x509_cert::spki::EncodePublicKey;

    keyringd_testkit::scenario! {
        group "KeyringdCertificateProfile::verify" {
            case "Issues a self-signed P-384 discovery record" {
                verify "the v3 certificate identifies the signing key and has a 100-year lifetime" {
                    let signer = p384::ecdsa::SigningKey::from_slice(&[5; 48]).unwrap();
                    let public = signer.verifying_key();
                    let key = PivPublicKey::new(public.to_sec1_point(false).as_bytes().to_vec()).unwrap();
                    let spki = public.to_public_key_der().unwrap();
                    let cert = KeyringdCertificateProfile::builder(spki.as_bytes()).unwrap()
                        .build::<_, p384::ecdsa::DerSignature>(&signer).unwrap().to_der().unwrap();
                    assert_eq!(KeyringdCertificateProfile::verify(spki.as_bytes(), &cert).unwrap().0, key);
                    let parsed = Certificate::from_der(&cert).unwrap();
                    let body = parsed.tbs_certificate();
                    assert_eq!(body.version(), Version::V3);
                    let validity = body.validity();
                    assert_eq!(
                        validity.not_after.to_unix_duration() - validity.not_before.to_unix_duration(),
                        Duration::from_secs(100 * 365 * 86400),
                    );
                    assert_eq!(body.extensions().unwrap().len(), 3);
                    assert_eq!(body.get_extension::<BasicConstraints>().unwrap(),
                        Some((true, BasicConstraints { ca: false, path_len_constraint: None })));
                    assert_eq!(body.get_extension::<KeyUsage>().unwrap(),
                        Some((true, KeyUsage(KeyUsages::DigitalSignature.into()))));
                    let identifier = SubjectKeyIdentifier::try_from(
                        SubjectPublicKeyInfoRef::from_der(spki.as_bytes()).unwrap()
                    ).unwrap();
                    assert_eq!(body.get_extension::<SubjectKeyIdentifier>().unwrap(),
                        Some((false, identifier)));
                }
            }
            case "Checks issuer, subject, key and signature" {
                verify "reject a foreign record, a key mismatch and a damaged signature" {
                    let signer = p256::ecdsa::SigningKey::from_slice(&[9; 32]).unwrap();
                    let public = signer.verifying_key();
                    let key = PivPublicKey::new(public.to_sec1_point(false).as_bytes().to_vec()).unwrap();
                    let spki = public.to_public_key_der().unwrap();
                    let spki = spki.as_bytes();
                    let mut cert = KeyringdCertificateProfile::builder(spki)
                        .unwrap()
                        .build::<_, p256::ecdsa::DerSignature>(&signer)
                        .unwrap()
                        .to_der()
                        .unwrap();
                    assert_eq!(KeyringdCertificateProfile::verify(spki, &cert).unwrap().0, key);
                    let foreign = CertificateBuilder::new(
                        KeyringdCertificateProfile("CN=Other".parse().unwrap()),
                        SerialNumber::from(1u32),
                        Validity::from_now(Duration::from_secs(86400)).unwrap(),
                        SubjectPublicKeyInfo::from_der(spki).unwrap(),
                    ).unwrap().build::<_, p256::ecdsa::DerSignature>(&signer).unwrap().to_der().unwrap();
                    assert!(KeyringdCertificateProfile::verify(spki, &foreign).is_err());
                    assert!(KeyringdCertificateProfile::verify(&[], &cert).is_err());
                    *cert.last_mut().unwrap() ^= 1;
                    assert!(KeyringdCertificateProfile::verify(spki, &cert).is_err());
                }
            }
        }
    }
}
