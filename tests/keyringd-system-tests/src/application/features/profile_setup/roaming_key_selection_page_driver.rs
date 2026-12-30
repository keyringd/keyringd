use anyhow::Result;

pub trait RoamingKeySelectionPageDriver {
    fn candidate_labels(&self) -> Result<Vec<String>>;
    fn select_roaming_key(&self, label: &str) -> Result<()>;
    fn continue_recovery(&self) -> Result<()>;
}
