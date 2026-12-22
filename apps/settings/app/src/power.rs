//! The model's power port on the machine: power-profiles-daemon and UPower, through the same
//! `alder-system` calls quick settings makes.

use alder_settings_model::power::{PowerHeard, PowerPort};
use alder_shell_model::quick::Profile;
use alder_system::System;

/// This machine's power state; nothing is there without a system bus.
pub struct Machine(pub System);

impl PowerPort for Machine {
    fn read(&self) -> PowerHeard {
        PowerHeard {
            mode: self.0.profile(),
            offered: self.0.profiles_offered(),
            battery: self.0.battery(),
            lid: self.0.has_lid(),
        }
    }

    fn set_mode(&self, mode: Profile) {
        self.0.set_profile(mode);
    }
}
