#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UsbKeyMethod {
    #[default]
    Passkey,
    Piv,
}
