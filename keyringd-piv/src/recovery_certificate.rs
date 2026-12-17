use anyhow::{Context, Result, ensure};
use keyringd_core::model::roaming_key::PivKey;
use std::time::Duration;
use x509_cert::{
    Certificate, SubjectPublicKeyInfo, TbsCertificate,
    builder::{self, CertificateBuilder, profile::BuilderProfile},
    der::{Decode, Encode},
    ext::Extension,
    name::Name,
    serial_number::SerialNumber,
    spki::SubjectPublicKeyInfoRef,
    time::Validity,
};

/// A self-signed discovery record, not an X.509 certification authority.
pub(crate) struct RecoveryCertificate(Name);

impl BuilderProfile for RecoveryCertificate {
    fn get_issuer(&self, subject: &Name) -> Name {
        subject.clone()
    }
    fn get_subject(&self) -> Name {
        self.0.clone()
    }
    fn build_extensions(
        &self,
        _: SubjectPublicKeyInfoRef<'_>,
        _: SubjectPublicKeyInfoRef<'_>,
        _: &TbsCertificate,
    ) -> builder::Result<Vec<Extension>> {
        Ok(vec![])
    }
}
impl RecoveryCertificate {
    fn name(validity: &Validity) -> Result<Name> {
        let created = validity.not_before.to_date_time();
        Ok(format!("CN=Keyringd SSH {created},O=Keyringd").parse()?)
    }

    pub(crate) fn builder(spki: &[u8]) -> Result<CertificateBuilder<Self>> {
        let validity = Validity::from_now(Duration::from_secs(365 * 86400 * 20))?;
        let mut serial = [0; 16];
        getrandom::fill(&mut serial)?;
        Ok(CertificateBuilder::new(
            Self(Self::name(&validity)?),
            SerialNumber::new(&serial)?,
            validity,
            SubjectPublicKeyInfo::from_der(spki)?,
        )?)
    }

    pub(crate) fn verify(key: &PivKey, spki: &[u8], der: &[u8]) -> Result<()> {
        let cert = Certificate::from_der(der)?;
        let body = cert.tbs_certificate();
        ensure!(
            body.subject() == &Self::name(body.validity())? && body.issuer() == body.subject(),
            "foreign certificate"
        );
        ensure!(
            body.subject_public_key_info().to_der()? == spki,
            "certificate does not match slot"
        );
        let expected_oid = if key.public_key().len() == 65 {
            "1.2.840.10045.4.3.2"
        } else {
            "1.2.840.10045.4.3.3"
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
        key.verify(&body.to_der()?, signature)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use x509_cert::{builder::Builder, spki::EncodePublicKey};

    keyringd_testkit::scenario! {
        group "RecoveryCertificate::verify" {
            case "Accepts a P-384 discovery record" {
                verify "the certificate uses the matching public key and SHA-384 signature" {
                    let signer = p384::ecdsa::SigningKey::from_slice(&[5; 48]).unwrap();
                    let public = signer.verifying_key();
                    let key = PivKey::new(0x95, public.to_sec1_point(false).as_bytes().to_vec()).unwrap();
                    let spki = public.to_public_key_der().unwrap();
                    let cert = RecoveryCertificate::builder(spki.as_bytes()).unwrap()
                        .build::<_, p384::ecdsa::DerSignature>(&signer).unwrap().to_der().unwrap();
                    RecoveryCertificate::verify(&key, spki.as_bytes(), &cert).unwrap();
                }
            }
            case "Checks issuer, subject, key and signature" {
                verify "reject a foreign record, a key mismatch and a damaged signature" {
                    let signer = p256::ecdsa::SigningKey::from_slice(&[9; 32]).unwrap();
                    let public = signer.verifying_key();
                    let key = PivKey::new(0x82, public.to_sec1_point(false).as_bytes().to_vec()).unwrap();
                    let spki = public.to_public_key_der().unwrap();
                    let spki = spki.as_bytes();
                    let mut cert = RecoveryCertificate::builder(spki)
                        .unwrap()
                        .build::<_, p256::ecdsa::DerSignature>(&signer)
                        .unwrap()
                        .to_der()
                        .unwrap();
                    RecoveryCertificate::verify(&key, spki, &cert).unwrap();
                    let foreign = CertificateBuilder::new(
                        RecoveryCertificate("CN=Other".parse().unwrap()),
                        SerialNumber::from(1u32),
                        Validity::from_now(Duration::from_secs(86400)).unwrap(),
                        SubjectPublicKeyInfo::from_der(spki).unwrap(),
                    ).unwrap().build::<_, p256::ecdsa::DerSignature>(&signer).unwrap().to_der().unwrap();
                    assert!(RecoveryCertificate::verify(&key, spki, &foreign).is_err());
                    assert!(RecoveryCertificate::verify(&key, &[], &cert).is_err());
                    *cert.last_mut().unwrap() ^= 1;
                    assert!(RecoveryCertificate::verify(&key, spki, &cert).is_err());
                }
            }
        }
    }
}
