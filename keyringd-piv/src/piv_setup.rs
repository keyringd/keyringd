use anyhow::{Context, Result, ensure};
use keyringd_core::application::{PivFailure, PivPrompt};
use yubikit::{
    __internal::tlv::{tlv_append, tlv_encode},
    piv::{
        DEFAULT_MANAGEMENT_KEY, ManagementKey, ManagementKeyType, ObjectId, PivPin, PivSession,
        TouchPolicy,
    },
    piv_util,
    smartcard::SmartCardConnection,
};
use zeroize::Zeroizing;

#[derive(Debug, PartialEq, Eq)]
struct PivSetup {
    default_pin: bool,
    default_puk: bool,
    default_management: bool,
    algorithm: ManagementKeyType,
    touch: TouchPolicy,
}

impl PivSetup {
    fn read(session: &mut PivSession<impl SmartCardConnection>) -> Result<Self> {
        let pin = session.get_pin_metadata()?;
        let puk = session.get_puk_metadata()?;
        let management = session.get_management_key_metadata()?;
        ensure!(pin.attempts_remaining > 0, PivFailure::Blocked);
        let setup = Self {
            default_pin: pin.default_value,
            default_puk: puk.default_value,
            default_management: management.default_value,
            algorithm: management.key_type,
            touch: management.touch_policy,
        };
        // A blocked PUK can be intentional on an already configured key.
        ensure!(
            setup.prompt() != PivPrompt::SetUp || puk.attempts_remaining > 0,
            PivFailure::PukBlocked
        );
        Ok(setup)
    }

    fn prompt(&self) -> PivPrompt {
        if self.default_pin && self.default_puk && self.default_management {
            PivPrompt::SetUp
        } else {
            PivPrompt::Pin {
                default_pin: self.default_pin,
                default_puk: self.default_puk,
                default_management: self.default_management,
            }
        }
    }

    fn factory_key(&self) -> Result<ManagementKey> {
        Ok(ManagementKey::new(self.algorithm, DEFAULT_MANAGEMENT_KEY)?)
    }
}

/// Called only during profile creation, with exclusive access to the selected card.
pub(super) fn authorize(
    session: &mut PivSession<impl SmartCardConnection>,
    serial: u32,
    prompt: impl Fn(PivPrompt) -> Result<Zeroizing<String>>,
    check: impl Fn() -> Result<()>,
) -> Result<PivPin> {
    let state = PivSetup::read(session)?;
    let request = state.prompt();
    let input = prompt(request)?;
    check()?;
    ensure!(
        serial == session.get_serial()? && PivSetup::read(session)? == state,
        PivFailure::SettingsChanged
    );
    let pin = PivPin::new(&input)?;
    if request == PivPrompt::SetUp {
        PivPrompt::validate_new_pin(&input).map_err(anyhow::Error::msg)?;
        initialize(session, &state, &pin, check)?;
    } else {
        session.verify_pin(&pin)?;
        let key = if state.default_management {
            state.factory_key()?
        } else if let Some(key) = stored_key(session, state.algorithm)? {
            key
        } else {
            let digits = state.algorithm.key_len() * 2;
            let value = prompt(PivPrompt::ManagementKey { digits })?;
            check()?;
            ensure!(
                value.len() == digits && value.bytes().all(|b| b.is_ascii_hexdigit()),
                PivFailure::Management
            );
            let mut bytes = Zeroizing::new(Vec::with_capacity(digits / 2));
            for i in (0..digits).step_by(2) {
                bytes.push(u8::from_str_radix(&value[i..i + 2], 16)?);
            }
            ManagementKey::new(state.algorithm, &bytes)?
        };
        session.authenticate(&key).context(PivFailure::Management)?;
    }
    Ok(pin)
}

pub(super) fn stored_key(
    session: &mut PivSession<impl SmartCardConnection>,
    algorithm: ManagementKeyType,
) -> Result<Option<ManagementKey>> {
    let entries = Zeroizing::new(piv_util::get_pivman_protected_data(session)?);
    Ok(entries
        .iter()
        .find(|(tag, _)| *tag == piv_util::TAG_PIVMAN_KEY)
        .map(|(_, bytes)| ManagementKey::new(algorithm, bytes))
        .transpose()?)
}

// Pivman object layout from yubikit::piv_util. Its combined setter activates the
// random key before storing it. A disconnect there would lose the only copy.
const ADMIN_DATA: u32 = 0x5fff00;
const FLAGS: u32 = 0x81;
const PROTECTED: u8 = 0x02;

fn initialize(
    session: &mut PivSession<impl SmartCardConnection>,
    state: &PivSetup,
    pin: &PivPin,
    check: impl Fn() -> Result<()>,
) -> Result<()> {
    let old_pin = PivPin::new("123456")?;
    let old_puk = PivPin::new("12345678")?;
    let factory = state.factory_key()?;
    let mut bytes = Zeroizing::new(vec![0; state.algorithm.key_len()]);
    getrandom::fill(&mut bytes)?;
    let new_key = ManagementKey::new(state.algorithm, &bytes)?;
    let touch = match state.touch {
        TouchPolicy::Always => true,
        TouchPolicy::Never | TouchPolicy::Default => false,
        _ => anyhow::bail!(PivFailure::Storage),
    };
    session.verify_pin(&old_pin)?;
    session
        .authenticate(&factory)
        .context(PivFailure::Management)?;
    let mut public = piv_util::get_pivman_data(session).context(PivFailure::Storage)?;
    let protected =
        Zeroizing::new(piv_util::get_pivman_protected_data(session).context(PivFailure::Storage)?);
    ensure!(
        !protected
            .iter()
            .any(|(tag, _)| *tag == piv_util::TAG_PIVMAN_KEY),
        PivFailure::Storage
    );
    if let Some((_, flags)) = public.iter_mut().rfind(|(tag, _)| *tag == FLAGS) {
        flags[0] |= PROTECTED;
    } else {
        public.push((FLAGS, vec![PROTECTED]));
    }
    let mut admin = Vec::new();
    for (tag, value) in public {
        tlv_append(&mut admin, tag, &value);
    }
    let mut inner = Zeroizing::new(Vec::new());
    for (tag, value) in protected.iter() {
        tlv_append(&mut inner, *tag, value);
    }
    tlv_append(&mut inner, piv_util::TAG_PIVMAN_KEY, &bytes);
    let payload = Zeroizing::new(tlv_encode(0x88, &inner));

    // Defer cancellation until the shared settings are consistent. Never retry
    // a credential change after an ambiguous response.
    check()?;
    session
        .change_puk(&old_puk, pin)
        .context(PivFailure::SetupInterrupted)?;
    session
        .change_pin(&old_pin, pin)
        .context(PivFailure::SetupInterrupted)?;
    let mut protect = || -> Result<()> {
        session.verify_pin(pin)?;
        session.authenticate(&factory)?;
        session.put_object(ObjectId::Printed, Some(&payload))?;
        let saved = Zeroizing::new(piv_util::get_pivman_protected_data(session)?);
        ensure!(
            saved
                .iter()
                .any(|(tag, value)| *tag == piv_util::TAG_PIVMAN_KEY && value == &*bytes),
            PivFailure::Storage
        );
        session.set_management_key(&new_key, touch)?;
        session.authenticate(&new_key)?;
        session.put_object_raw(ADMIN_DATA, Some(&tlv_encode(0x80, &admin)))?;
        ensure!(
            piv_util::has_stored_key(&piv_util::get_pivman_data(session)?),
            PivFailure::Storage
        );
        let updated = PivSetup::read(session)?;
        ensure!(
            !updated.default_pin && !updated.default_puk && !updated.default_management,
            PivFailure::SettingsChanged
        );
        Ok(())
    };
    protect().context(PivFailure::ProtectionInterrupted)
}

#[cfg(test)]
mod tests;
