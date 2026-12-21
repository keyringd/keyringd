/// A decoded PIV signature.
pub enum PivSignature {
    EcdsaP256(p256::ecdsa::Signature),
    EcdsaP384(p384::ecdsa::Signature),
}
