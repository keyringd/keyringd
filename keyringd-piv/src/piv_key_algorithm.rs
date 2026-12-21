#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PivKeyAlgorithm {
    #[default]
    EccP256,
    EccP384,
}
