#[derive(Debug)]
pub struct ProfileSetupForm {
    pub create_enabled: bool,
    pub create_label: String,
    pub messages: Vec<String>,
}
