use crate::model::roaming_key::PivKey;

/// Called on a blocking worker. Return the token's DER-encoded ECDSA signature.
pub trait PivService: Send + Sync {
    fn enrollment(&self) -> Option<&dyn super::PivEnrollment> {
        None
    }
    fn sign(
        &self,
        key: &PivKey,
        message: &[u8],
    ) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>>;
}
