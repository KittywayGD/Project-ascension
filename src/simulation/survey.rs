//! Station de prospection : balaie les gisements dans son rayon et les enregistre sur la carte.
//!
//! Consommation nulle au repos ; en cours de relevé, consomme `active_power_w` (1 kW dans le
//! catalogue) pendant `scan_ticks` (200 ticks = 10 s à pleine alimentation). Une coupure de
//! courant suspend le relevé sans perdre l'avancement.

use serde::{Deserialize, Serialize};

use super::clock::TICK_RATE_HZ;
use super::production::{FULL_POWER, MachineState};
use super::sim_world::BuildingKind;
use crate::catalog::game;

/// État d'une station de prospection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SurveyState {
    /// Au repos : aucun courant demandé.
    #[default]
    Idle,
    /// Relevé en cours, alimenté.
    Scanning,
    /// Relevé en cours mais sans énergie (progression conservée).
    NoPower,
    /// Dernier relevé terminé : aucun courant demandé.
    Complete,
}

impl SurveyState {
    pub fn name(self) -> &'static str {
        match self {
            SurveyState::Idle => "au repos",
            SurveyState::Scanning => "relevé en cours",
            SurveyState::NoPower => "sans énergie (relevé en pause)",
            SurveyState::Complete => "relevé terminé",
        }
    }

    /// Équivalent pour le voyant lumineux du bâtiment.
    pub fn machine_state(self) -> MachineState {
        match self {
            SurveyState::Idle => MachineState::Off,
            SurveyState::Scanning => MachineState::Active,
            SurveyState::NoPower => MachineState::NoPower,
            SurveyState::Complete => MachineState::WaitingInput,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SurveyStation {
    /// Vrai tant qu'un relevé est lancé et non terminé.
    scanning: bool,
    /// Accumulateur entier en millièmes d'alimentation (`FULL_POWER` par tick).
    progress: u64,
    state: SurveyState,
    /// Nombre total de relevés achevés par cette station.
    scans_completed: u32,
    /// Nombre de gisements trouvés dans le rayon lors du dernier relevé.
    last_in_range: u32,
    /// Nombre de nouveaux gisements découverts lors du dernier relevé.
    last_new: u32,
}

impl SurveyStation {
    /// Lance un relevé s'il n'y en a pas déjà un en cours. Retourne `true` si lancé.
    pub fn start_scan(&mut self) -> bool {
        if self.scanning {
            return false;
        }
        self.scanning = true;
        self.progress = 0;
        self.state = SurveyState::Scanning;
        true
    }

    pub fn is_scanning(&self) -> bool {
        self.scanning
    }

    pub fn state(&self) -> SurveyState {
        self.state
    }

    pub fn scans_completed(&self) -> u32 {
        self.scans_completed
    }

    pub fn last_in_range(&self) -> u32 {
        self.last_in_range
    }

    pub fn last_new(&self) -> u32 {
        self.last_new
    }

    /// Enregistre le bilan du dernier relevé terminé.
    pub fn record_result(&mut self, in_range: u32, newly_found: u32) {
        self.last_in_range = in_range;
        self.last_new = newly_found;
    }

    /// Rayon de détection en mètres (lu dans le catalogue).
    pub fn radius_m(&self) -> f32 {
        game::survey_radius_m() as f32
    }

    /// Durée d'un relevé à pleine puissance, en ticks.
    pub fn scan_ticks(&self) -> u32 {
        game::survey_scan_ticks()
    }

    /// Durée d'un relevé à pleine puissance, en secondes.
    pub fn scan_seconds(&self) -> f32 {
        self.scan_ticks() as f32 / TICK_RATE_HZ as f32
    }

    /// Puissance demandée pendant un relevé, en watts.
    pub fn power_demand_w(&self) -> u64 {
        game::active_power_w(BuildingKind::SurveyStation)
    }

    /// Ne demande du courant que lorsqu'un relevé est actif.
    pub fn wants_power(&self) -> bool {
        self.scanning
    }

    fn threshold(&self) -> u64 {
        u64::from(self.scan_ticks()) * u64::from(FULL_POWER)
    }

    /// Avancement du relevé entre 0 et 1 (1 si le dernier relevé est terminé).
    pub fn progress_fraction(&self) -> f32 {
        if self.scanning {
            (self.progress as f32 / self.threshold().max(1) as f32).clamp(0.0, 1.0)
        } else if self.state == SurveyState::Complete {
            1.0
        } else {
            0.0
        }
    }

    /// Avance d'un tick avec l'alimentation `power` (millièmes). Retourne `true` sur le
    /// tick exact où le relevé s'achève.
    pub fn step(&mut self, power: u32) -> bool {
        if !self.scanning {
            self.state = if self.scans_completed > 0 {
                SurveyState::Complete
            } else {
                SurveyState::Idle
            };
            return false;
        }
        if power == 0 {
            self.state = SurveyState::NoPower;
            return false;
        }
        self.state = SurveyState::Scanning;
        self.progress += u64::from(power.min(FULL_POWER));
        let threshold = self.threshold();
        if self.progress >= threshold {
            self.progress = 0;
            self.scanning = false;
            self.state = SurveyState::Complete;
            self.scans_completed += 1;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_station_draws_no_power_and_scan_survives_power_cut() {
        let mut s = SurveyStation::default();
        assert_eq!(s.state(), SurveyState::Idle);
        assert!(!s.wants_power());
        assert_eq!(s.power_demand_w(), 1_000);
        assert_eq!(s.scan_ticks(), 200);
        assert!((s.radius_m() - 60.0).abs() < 1e-4);

        // Au repos, rien n'avance.
        assert!(!s.step(FULL_POWER));
        assert_eq!(s.progress_fraction(), 0.0);

        // Lancement du relevé : 100 ticks à pleine puissance = 50 %.
        assert!(s.start_scan());
        assert!(!s.start_scan(), "déjà en cours");
        assert!(s.wants_power());
        for _ in 0..100 {
            assert!(!s.step(FULL_POWER));
        }
        assert!((s.progress_fraction() - 0.5).abs() < 1e-4);

        // Coupure de courant : progression conservée.
        for _ in 0..50 {
            assert!(!s.step(0));
        }
        assert_eq!(s.state(), SurveyState::NoPower);
        assert!((s.progress_fraction() - 0.5).abs() < 1e-4);

        // Rétablissement : les 100 ticks restants terminent le relevé.
        for _ in 0..99 {
            assert!(!s.step(FULL_POWER));
        }
        assert!(s.step(FULL_POWER));
        assert_eq!(s.state(), SurveyState::Complete);
        assert!(!s.wants_power());
        assert_eq!(s.scans_completed(), 1);
        assert_eq!(s.progress_fraction(), 1.0);
    }
}
