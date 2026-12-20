use keyringd_core::application::PasskeyCredentialCandidate;
use keyringd_core::model::roaming_key::CredentialId;

#[derive(Clone, PartialEq)]
enum SelectionSource {
    Passkeys(Vec<PasskeyCredentialCandidate>),
    Piv,
}

#[derive(Clone, PartialEq)]
pub struct RoamingKeySelection {
    source: SelectionSource,
    labels: Vec<String>,
    selected_index: usize,
}

impl RoamingKeySelection {
    pub fn new(candidates: Vec<PasskeyCredentialCandidate>) -> Self {
        Self {
            labels: candidates.iter().map(|c| c.label().to_owned()).collect(),
            source: SelectionSource::Passkeys(candidates),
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

    pub(super) fn piv(labels: Vec<String>) -> Self {
        Self {
            source: SelectionSource::Piv,
            labels,
            selected_index: 0,
        }
    }

    pub(super) fn piv_index(&self) -> Option<usize> {
        matches!(self.source, SelectionSource::Piv).then_some(self.selected_index)
    }

    pub fn heading(&self) -> &'static str {
        match self.source {
            SelectionSource::Piv => "Choose a PIV key",
            SelectionSource::Passkeys(_) => crate::text::PROFILE_SETUP_CHOOSE_PASSKEY,
        }
    }

    pub fn description(&self) -> &'static str {
        match self.source {
            SelectionSource::Piv => "Choose the PIV key for the profile you want to recover.",
            SelectionSource::Passkeys(_) => crate::text::PROFILE_SETUP_CHOOSE_PASSKEY_DESCRIPTION,
        }
    }
    pub fn confirm_label(&self) -> &'static str {
        crate::text::CONTINUE
    }
    pub fn selected_id(&self) -> Option<CredentialId> {
        let SelectionSource::Passkeys(candidates) = &self.source else {
            return None;
        };
        candidates
            .get(self.selected_index)
            .map(|candidate| candidate.credential_id().clone())
    }
}
