/// Values observed in the product Profile Details window.
#[derive(Debug, PartialEq, Eq)]
pub struct ProfileDetails {
    pub status: String,
    pub device_key_signature_algorithm: String,
    pub roaming_key: String,
    pub ca_signature_algorithm: String,
    pub protection: String,
}
