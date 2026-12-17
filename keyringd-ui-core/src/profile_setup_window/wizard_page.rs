#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WizardPage {
    #[default]
    Name,
    Intent,
    Source,
    Device,
    Approval,
    Done,
}
