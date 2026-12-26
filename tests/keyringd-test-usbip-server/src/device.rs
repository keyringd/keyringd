use crate::Session;

/// Persistent state survives a host disconnect. Each import opens a fresh session.
pub trait Device: Send + Sync + 'static {
    fn descriptor(&self) -> [u8; 18];
    fn configuration(&self) -> Vec<u8>;
    fn strings(&self) -> Vec<String>;
    fn open(&self) -> Box<dyn Session>;
}
