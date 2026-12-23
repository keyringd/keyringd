#[derive(Clone, PartialEq)]
pub struct RoamingKeySelection {
    labels: Vec<String>,
    selected_index: usize,
}

impl RoamingKeySelection {
    pub fn new(labels: Vec<String>) -> Self {
        Self {
            labels,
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
}
