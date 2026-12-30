use crate::application::features::profile_setup::RoamingKeySelectionPageDriver;
use crate::application::platform::macos::UiDriver;
use anyhow::{Context, Result, ensure};
const CREDENTIAL_CONTINUE: &str = "profile-setup.credential-continue";
pub struct RoamingKeySelectionPage<'a> {
    pub(super) driver: UiDriver<'a>,
}
impl RoamingKeySelectionPageDriver for RoamingKeySelectionPage<'_> {
    fn candidate_labels(&self) -> Result<Vec<String>> {
        self.driver
            .wait_until(CREDENTIAL_CONTINUE, "to allow selection", |element| {
                element.enabled == Some(true)
            })?;
        Ok(self
            .visible_candidates()?
            .into_iter()
            .map(|(_, name)| name)
            .collect())
    }
    fn select_roaming_key(&self, name: &str) -> Result<()> {
        let candidates = self.visible_candidates()?;
        let matches: Vec<_> = candidates
            .iter()
            .filter(|(_, title)| title == name)
            .collect();
        ensure!(
            matches.len() == 1,
            "expected one Roaming Key named {name:?}: {candidates:?}"
        );
        let id = &matches[0].0;
        self.driver.press(id)?;
        self.driver.wait_value(id, "1")?;
        self.driver
            .wait_until(CREDENTIAL_CONTINUE, "to allow continuing", |element| {
                element.enabled == Some(true)
            })?;
        Ok(())
    }

    fn continue_recovery(&self) -> Result<()> {
        self.driver.press(CREDENTIAL_CONTINUE)
    }
}

impl RoamingKeySelectionPage<'_> {
    fn visible_candidates(&self) -> Result<Vec<(String, String)>> {
        let mut candidates = Vec::new();
        for id in self.driver.identifiers("profile-setup.credential.")? {
            if let Some(element) = self.driver.find_element(&id)?
                && element.hidden != Some(true)
            {
                candidates.push((
                    id,
                    element
                        .title
                        .context("Roaming Key candidate has no displayed name")?,
                ));
            }
        }
        Ok(candidates)
    }
}
