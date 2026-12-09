use crate::protocol::codec::SshReader;
use crate::{
    EcdsaP384SshSignature, SkEcdsaSshSignature, SshCertificate, SshCertificateBody,
    SshCertificateFields, SshCertificateType, SshEllipticCurve, SshKeyAlgorithm, SshPublicKey,
    SshSignature, SshSignatureAlgorithm, WebAuthnEcdsaSshSignature,
};
use p384::elliptic_curve::sec1::ToSec1Point;

keyringd_testkit::scenario! {
    group "OpenSSH PROTOCOL.u2f P-384 key formats" {
        case "Encodes a P-384 security key and certificate" {
            spec "https://github.com/openssh/openssh-portable/blob/master/PROTOCOL.u2f#ssh-u2f-key-formats"
            verify "the algorithm, curve, point and application occupy the specified SSH fields" {
                let q = p384::SecretKey::from_slice(&[3; 48]).unwrap()
                    .public_key().to_sec1_point(false);
                let key = SshPublicKey::from_sk_ecdsa_pubkey(
                    SshEllipticCurve::NistP384, q.as_bytes(), "ssh:keyringd",
                ).unwrap();
                let encoded = key.to_bytes();
                let mut reader = SshReader::new(&encoded);
                assert_eq!(reader.read_string().unwrap(), SshKeyAlgorithm::SkEcdsaSha2NistP384.as_bytes());
                assert_eq!(reader.read_string().unwrap(), b"nistp384");
                assert_eq!(reader.read_string().unwrap(), q.as_bytes());
                assert_eq!(reader.read_string().unwrap(), b"ssh:keyringd");
                assert!(reader.remaining().is_empty());
                assert_eq!(SshPublicKey::from_bytes(&encoded).unwrap(), key);

                let body = SshCertificateBody::from_public_key(
                    vec![7; 32], key.clone(), SshCertificateFields {
                        serial: 1,
                        certificate_type: SshCertificateType::User,
                        key_id: b"p384".to_vec(),
                        valid_principals: vec![b"user".to_vec()],
                        valid_after: 1,
                        valid_before: u64::MAX,
                        critical_options: vec![],
                        extensions: vec![],
                        reserved: vec![],
                        signature_key: key.clone(),
                    },
                );
                let signature = SshSignature::SkEcdsaP384(SkEcdsaSshSignature::<48>::new(
                    EcdsaP384SshSignature::new([1; 48], [2; 48]), 5, 42,
                ));
                let certificate = body.prepare().unwrap().with_signature(signature);
                assert_eq!(certificate.algorithm(), SshKeyAlgorithm::SkEcdsaSha2NistP384Certificate);
                assert_eq!(certificate.public_key(), key);
                assert_eq!(SshCertificate::from_bytes(&certificate.to_bytes()).unwrap(), certificate);
            }
        }
    }
}

keyringd_testkit::scenario! {
    group "OpenSSH PROTOCOL.u2f P-384 signature formats" {
        case "Encodes SK and WebAuthn signatures with 48-byte ECDSA scalars" {
            spec "https://github.com/openssh/openssh-portable/blob/master/PROTOCOL.u2f#ssh-u2f-signatures"
            verify "each P-384 signature has the correct algorithm name and SSH field order" {
                let ecdsa = EcdsaP384SshSignature::new([0x81; 48], [2; 48]);
                let signatures = [
                    SshSignature::SkEcdsaP384(SkEcdsaSshSignature::<48>::new(ecdsa.clone(), 5, 42)),
                    SshSignature::WebAuthnSkEcdsaP384(WebAuthnEcdsaSshSignature::<48>::new(
                        ecdsa.clone(), 0x85, 43, "https://keyringd.com".into(),
                        b"client data".to_vec(), vec![0xa0],
                    )),
                ];
                for (signature, expected_algorithm) in signatures.into_iter().zip([
                    SshSignatureAlgorithm::SkEcdsaSha2NistP384,
                    SshSignatureAlgorithm::WebAuthnSkEcdsaSha2NistP384,
                ]) {
                    let encoded = signature.to_bytes();
                    let mut reader = SshReader::new(&encoded);
                    assert_eq!(reader.read_string().unwrap(), expected_algorithm.as_bytes());
                    assert_eq!(reader.read_string().unwrap(), ecdsa.to_bytes());
                    assert_eq!(reader.read_u8().unwrap(), if matches!(signature, SshSignature::SkEcdsaP384(_)) { 5 } else { 0x85 });
                    assert_eq!(reader.read_u32().unwrap(), if matches!(signature, SshSignature::SkEcdsaP384(_)) { 42 } else { 43 });
                    if matches!(signature, SshSignature::WebAuthnSkEcdsaP384(_)) {
                        assert_eq!(reader.read_string().unwrap(), b"https://keyringd.com");
                        assert_eq!(reader.read_string().unwrap(), b"client data");
                        assert_eq!(reader.read_string().unwrap(), [0xa0]);
                    }
                    assert!(reader.remaining().is_empty());
                    assert_eq!(SshSignature::from_bytes(&encoded).unwrap(), signature);
                }
            }
        }
    }
}
