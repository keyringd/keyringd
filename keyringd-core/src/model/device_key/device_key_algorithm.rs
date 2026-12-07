#[derive(Debug, Clone, Copy)]
pub enum DeviceKeyAlgorithm {
    EcdsaP256,
    EcdsaP384,
    #[allow(dead_code)]
    Ed25519,
}
