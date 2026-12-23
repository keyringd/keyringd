#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStatus {
    Completed,
    Current,
    Upcoming,
}

impl StepStatus {
    pub fn description(self) -> &'static str {
        match self {
            Self::Completed => "Completed",
            Self::Current => "Current step",
            Self::Upcoming => "Upcoming",
        }
    }
}
