use keyringd_core::application::PasskeyCredentialCandidate;
use keyringd_core::model::roaming_key::CredentialId;

#[derive(Clone, PartialEq)]
pub struct RoamingKeySelection {
    candidates: Vec<PasskeyCredentialCandidate>,
    piv: Vec<keyringd_core::application::PivCandidate>,
    labels: Vec<String>,
    selected_index: usize,
}

impl RoamingKeySelection {
    pub fn new(candidates: Vec<PasskeyCredentialCandidate>) -> Self {
        Self {
            labels: candidates.iter().map(|c| c.label().to_owned()).collect(),
            piv: Vec::new(),
            candidates,
            selected_index: 0,
        }
    }

    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    pub fn selected_index(&self) -> usize {
        self.selected_index
    }

    pub fn select(&mut self, index: usize) {
        if index < self.labels.len() {
            self.selected_index = index;
        }
    }

    pub(super) fn from_piv(piv: Vec<keyringd_core::application::PivCandidate>) -> Self {
        use keyringd_core::application::PivCandidate;
        let labels = piv
            .iter()
            .map(|item| match item {
                PivCandidate::Create { serial } => format!("YubiKey {serial}"),
                PivCandidate::Recover { serial, key } => format!(
                    "YubiKey {serial} · {:02X} · {} · {}…",
                    key.slot(),
                    if key.public_key().len() == 65 {
                        "P-256"
                    } else {
                        "P-384"
                    },
                    &key.fingerprint()[..12]
                ),
                PivCandidate::FindPasskey => "Find a Passkey on a USB security key".into(),
            })
            .collect();
        Self {
            labels,
            piv,
            candidates: Vec::new(),
            selected_index: 0,
        }
    }
    pub(super) fn piv(&self) -> Option<&keyringd_core::application::PivCandidate> {
        self.piv.get(self.selected_index)
    }
    pub fn heading(&self) -> &'static str {
        match self.piv() {
            Some(keyringd_core::application::PivCandidate::Create { .. }) => "Create a PIV key",
            Some(_) => "Choose a Roaming Key",
            None => crate::text::PROFILE_SETUP_CHOOSE_PASSKEY,
        }
    }
    pub fn description(&self) -> &'static str {
        match self.piv() {
            Some(keyringd_core::application::PivCandidate::Create { .. }) => {
                "Create PIV Key uses one empty retired key management slot (82–95). Continue only if you can use these slots. The key stays on the YubiKey when you delete this Profile."
            }
            Some(_) => {
                "Choose an existing PIV key by slot, curve and SHA-256 fingerprint, or search for a Passkey."
            }
            None => crate::text::PROFILE_SETUP_CHOOSE_PASSKEY_DESCRIPTION,
        }
    }
    pub fn confirm_label(&self) -> &'static str {
        match self.piv() {
            Some(keyringd_core::application::PivCandidate::Create { .. }) => "Create PIV Key",
            _ => crate::text::CONTINUE,
        }
    }
    pub fn selected_id(&self) -> Option<CredentialId> {
        self.candidates
            .get(self.selected_index)
            .map(|candidate| candidate.credential_id().clone())
    }
}
