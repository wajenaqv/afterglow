// DeskPet: a small ASCII pet in a corner of the desktop that mirrors job
// state (docs/deskpet.md; drawn by native/src/overlay/pet.rs). Off until
// switched on (Settings → jobs). The pet only ever sees job names, states
// and counts, never content.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::host::Host;
use crate::settings;

pub const PETS: &[&str] = &["cat", "duck", "blob", "robot"];
pub const CORNERS: &[&str] = &["bottom-right", "bottom-left", "top-right", "top-left"];

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Prefs {
    pub on: bool,
    /// The main pet: one of PETS. Extra jobs bring guest pets.
    pub pet: String,
    /// Which corner the party sits in: one of CORNERS
    pub corner: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { on: false, pet: "cat".into(), corner: "bottom-right".into() }
    }
}

impl Prefs {
    pub fn tidy(mut self) -> Self {
        if !PETS.contains(&self.pet.as_str()) {
            self.pet = "cat".into();
        }
        if !CORNERS.contains(&self.corner.as_str()) {
            self.corner = "bottom-right".into();
        }
        self
    }
}

/// Tell the walls the pet's settings (nativewall.rs passes it to the overlay)
pub fn emit(app: &AppHandle) {
    let prefs = app.state::<Host>().settings.lock().unwrap().deskpet.clone();
    crate::nativewall::event("deskpet", serde_json::to_value(prefs).unwrap_or_default());
}

#[tauri::command]
pub fn set_deskpet(app: AppHandle, deskpet: Prefs) {
    let snapshot = {
        let host = app.state::<Host>();
        let mut s = host.settings.lock().unwrap();
        s.deskpet = deskpet.tidy();
        s.clone()
    };
    settings::save(&app, &snapshot);
    emit(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_in_older_settings_and_tidied() {
        let s: settings::Settings = serde_json::from_str("{}").unwrap();
        assert!(!s.deskpet.on && s.deskpet.pet == "cat");
        let p = Prefs { on: true, pet: "dragon".into(), corner: "middle".into() }.tidy();
        assert_eq!((p.pet.as_str(), p.corner.as_str()), ("cat", "bottom-right"));
    }
}
