/// A request for user input. Only SetUp authorizes changing shared credentials.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PivPrompt {
    Pin {
        default_pin: bool,
        default_puk: bool,
        default_management: bool,
    },
    SetUp,
    ManagementKey {
        digits: usize,
    },
}

impl PivPrompt {
    pub fn validate_new_pin(value: &str) -> Result<(), &'static str> {
        // One value must be valid as both a PIN and a PUK on all supported firmware.
        if !(6..=8).contains(&value.len())
            || !value.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
        {
            return Err("Use 6 to 8 printable ASCII characters.");
        }
        if matches!(value, "123456" | "12345678") {
            return Err("Choose a PIN different from the default PIN and PUK.");
        }
        Ok(())
    }
}
