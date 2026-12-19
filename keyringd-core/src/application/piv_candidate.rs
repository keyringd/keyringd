use crate::model::roaming_key::PivKey;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PivCandidate {
    Recover { serial: u32, key: PivKey },
    FindPasskey,
}
