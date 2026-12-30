use serde::{Deserialize, Serialize};

/// The Linux broker resolves these fixtures locally. Clients cannot supply host ports.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsbIpTarget {
    Fido(String),
    Piv,
}
