//! Règles de placement des bâtiments, en Rust pur.
//!
//! Règle retenue pour le terrain irrégulier : le bâtiment repose sur une **fondation
//! automatique** qui va du point le plus bas de son emprise jusqu'à un plateau posé
//! juste au-dessus du point le plus haut. Hors gisement, la position est calée sur une
//! grille horizontale de 1 m ; un extracteur, lui, s'aligne sur le centre du gisement.

use std::collections::BTreeMap;

use bevy::math::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::collision::{Obstacle, ray_aabb};
use crate::simulation::energy::POLE_RANGE_M;
use crate::simulation::fluids::{FluidPort, PipeError};
use crate::simulation::modules::{ModuleError, ModuleKind};
use crate::simulation::sim_world::{BuildingId, BuildingKind, ConveyorError, SimWorld};
use crate::world::deposits::{DepositField, DepositId, INTAKE_MIN_DEPTH_M};
use crate::world::generation::HeightField;
use crate::world::rocks::RockField;
use crate::world::vegetation::Vegetation;

/// Pas de la grille de placement hors gisement.
pub const GRID_M: f32 = 1.0;
/// Hauteur maximale d'une fondation (au-delà, le terrain est jugé trop pentu).
pub const MAX_FOUNDATION_M: f32 = 2.5;
/// Pilotis d'une centrale à charbon posée dans l'eau : plus hauts qu'une fondation.
pub const MAX_PIER_M: f32 = 6.0;
/// Plateau d'une construction sur l'eau, au-dessus de la mer (y = 0).
pub const DECK_ABOVE_SEA_M: f32 = 0.4;
/// Profondeur d'eau maximale sous le centre d'une construction sur pilotis.
pub const MAX_PIER_DEPTH_M: f32 = 3.0;
/// Côté d'une fondation et pas de leur grille mondiale.
pub const FOUNDATION_CELL_M: f32 = 4.0;
/// Les fondations posées sur le terrain ont leur dessus à un multiple de 50 cm.
pub const FOUNDATION_LEVEL_M: f32 = 0.5;
/// Hauteur gagnée en empilant une fondation sur une autre.
pub const FOUNDATION_STACK_M: f32 = 1.0;
/// Hauteur maximale du pilier sous une fondation.
pub const MAX_SLAB_SUPPORT_M: f32 = 8.0;

/// Encombrement d'un type de bâtiment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dims {
    /// Demi-côté de l'emprise carrée.
    pub half: f32,
    /// Hauteur au-dessus du plateau (sommet le plus haut).
    pub height: f32,
    /// Hauteur d'accroche des câbles au-dessus du plateau.
    pub cable_height: f32,
}

/// Hauteur des ateliers génériques (presse, tour, fonderie, bobineuse, four de verrerie).
pub fn workshop_height(kind: BuildingKind) -> f32 {
    match kind {
        BuildingKind::Press => 3.2,
        BuildingKind::Foundry => 3.4,
        BuildingKind::Kiln => 2.8,
        BuildingKind::ProcessPlant => 3.0,
        // Colonne de distillation.
        BuildingKind::Refinery => 4.6,
        BuildingKind::ElectrolysisCell => 2.2,
        BuildingKind::Bench => 2.2,
        BuildingKind::Autoclave => 3.0,
        BuildingKind::Cleanroom => 3.2,
        BuildingKind::Hangar => 3.8,
        _ => 2.4,
    }
}

pub fn dims(kind: BuildingKind) -> Dims {
    match kind {
        BuildingKind::Extractor => Dims {
            half: 1.5,
            // Jusqu'au voyant posé sur la tête laser.
            height: 3.1,
            cable_height: 1.45,
        },
        BuildingKind::Generator => Dims {
            half: 1.5,
            height: 2.4,
            cable_height: 2.25,
        },
        BuildingKind::Furnace => Dims {
            half: 1.5,
            height: 3.2,
            cable_height: 2.05,
        },
        BuildingKind::Storage => Dims {
            half: 1.0,
            height: 1.4,
            cable_height: 1.2,
        },
        BuildingKind::Pole => Dims {
            half: 0.3,
            height: 4.2,
            cable_height: 4.0,
        },
        BuildingKind::Hub => Dims {
            half: 1.5,
            height: 3.4,
            cable_height: 2.0,
        },
        BuildingKind::Assembler => Dims {
            half: 1.5,
            // Jusqu'au haut du portique.
            height: 2.6,
            cable_height: 1.9,
        },
        BuildingKind::Crusher => Dims {
            half: 1.5,
            // Jusqu'au voyant posé sur la trémie.
            height: 2.7,
            cable_height: 1.9,
        },
        BuildingKind::Mill => Dims {
            half: 1.5,
            // Jusqu'au haut des cylindres.
            height: 2.3,
            cable_height: 1.6,
        },
        BuildingKind::Press
        | BuildingKind::Lathe
        | BuildingKind::Foundry
        | BuildingKind::Winder
        | BuildingKind::Kiln
        | BuildingKind::ProcessPlant
        | BuildingKind::Refinery
        | BuildingKind::ElectrolysisCell
        | BuildingKind::Bench
        | BuildingKind::Autoclave
        | BuildingKind::Cleanroom
        | BuildingKind::Hangar => Dims {
            half: 1.5,
            // Jusqu'au sommet du bloc de l'atelier (voir `workshop_look` dans `building/mod.rs`).
            height: workshop_height(kind),
            cable_height: 1.7,
        },
        BuildingKind::BiomassBurner => Dims {
            half: 1.0,
            // Jusqu'au haut de la cheminée.
            height: 2.7,
            cable_height: 1.5,
        },
        BuildingKind::Splitter | BuildingKind::SmartSplitter | BuildingKind::Merger => Dims {
            half: 1.0,
            height: 1.1,
            cable_height: 0.0,
        },
        BuildingKind::Workbench => Dims {
            half: 1.0,
            height: 1.5,
            cable_height: 0.0,
        },
        BuildingKind::SurveyStation => Dims {
            half: 1.0,
            // Jusqu'au haut de l'antenne radar.
            height: 3.4,
            cable_height: 1.8,
        },
        BuildingKind::AccumulatorBank => Dims {
            half: 1.5,
            // Jusqu'au sommet des barres collectrices.
            height: 2.5,
            cable_height: 2.0,
        },
        BuildingKind::Foundation => Dims {
            half: FOUNDATION_CELL_M / 2.0,
            // Le dessus de la dalle est le plateau : rien ne dépasse au-dessus.
            height: 0.0,
            cable_height: 0.0,
        },
        BuildingKind::CoalGenerator => Dims {
            half: 2.0,
            // Jusqu'au haut de la cheminée.
            height: 4.6,
            cable_height: 2.6,
        },
        BuildingKind::WaterIntake => Dims {
            half: 1.0,
            // Jusqu'au haut du moteur de pompe.
            height: 1.9,
            cable_height: 1.4,
        },
        BuildingKind::AirIntake => Dims {
            half: 1.0,
            // Jusqu'au haut de la grille d'admission.
            height: 2.2,
            cable_height: 1.4,
        },
        BuildingKind::HeliumWell => Dims {
            half: 1.5,
            // Jusqu'au sommet du chevalet de captage.
            height: 3.2,
            cable_height: 1.8,
        },
        BuildingKind::FluidReservoir => Dims {
            half: 1.5,
            height: 3.2,
            cable_height: 0.0,
        },
    }
}

/// Positions locales des sorties (faces où un convoyeur se branche), à rotation 0, dans
/// l'ordre des ports (leur nombre est celui de `BuildingKind::output_ports`). Le
/// répartiteur en a trois : devant, à gauche et à droite.
pub fn output_ports(kind: BuildingKind) -> &'static [Vec3] {
    const EXTRACTOR: [Vec3; 1] = [Vec3::new(0.0, 0.6, -1.5)];
    const FURNACE: [Vec3; 1] = [Vec3::new(0.0, 0.7, -1.5)];
    const CRAFTER: [Vec3; 1] = [Vec3::new(0.0, 0.6, -1.5)];
    const STORAGE: [Vec3; 1] = [Vec3::new(0.0, 0.5, -1.0)];
    const ROUTER_FRONT: [Vec3; 1] = [Vec3::new(0.0, 0.5, -1.0)];
    const ROUTER_SIDES: [Vec3; 3] = [
        Vec3::new(0.0, 0.5, -1.0),
        Vec3::new(-1.0, 0.5, 0.0),
        Vec3::new(1.0, 0.5, 0.0),
    ];
    if kind.crafter().is_some() {
        return if kind.output_ports() > 0 {
            &CRAFTER
        } else {
            &[]
        };
    }
    match kind {
        BuildingKind::Extractor => &EXTRACTOR,
        BuildingKind::Furnace => &FURNACE,
        BuildingKind::Storage => &STORAGE,
        BuildingKind::Splitter | BuildingKind::SmartSplitter => &ROUTER_SIDES,
        BuildingKind::Merger => &ROUTER_FRONT,
        _ => &[],
    }
}

/// Emplacements de module : points du toit (repère local) où un module se pose.
/// Leur nombre est celui de `BuildingKind::module_slots`.
pub fn module_sockets(kind: BuildingKind) -> &'static [Vec3] {
    const EXTRACTOR: [Vec3; 2] = [Vec3::new(-0.75, 1.4, 0.6), Vec3::new(0.75, 1.4, 0.6)];
    const FURNACE: [Vec3; 2] = [Vec3::new(-0.55, 2.0, 0.55), Vec3::new(0.5, 2.0, -0.5)];
    // Devant le portique, sur le plateau du toit.
    const ASSEMBLER: [Vec3; 2] = [Vec3::new(-0.7, 1.4, -0.7), Vec3::new(0.7, 1.4, -0.7)];
    // Sur le plateau, devant la trémie.
    const CRUSHER: [Vec3; 2] = [Vec3::new(-0.7, 1.22, -0.75), Vec3::new(0.7, 1.22, -0.75)];
    // Sur le capot, à l'arrière des cylindres.
    const MILL: [Vec3; 2] = [Vec3::new(-0.7, 1.02, 0.75), Vec3::new(0.7, 1.02, 0.75)];
    // Ateliers génériques : devant le bloc de l'atelier, sur le plateau.
    const WORKSHOP: [Vec3; 2] = [Vec3::new(-0.7, 1.12, -0.75), Vec3::new(0.7, 1.12, -0.75)];
    match kind {
        BuildingKind::Press
        | BuildingKind::Lathe
        | BuildingKind::Foundry
        | BuildingKind::Winder
        | BuildingKind::Kiln
        | BuildingKind::ProcessPlant
        | BuildingKind::Refinery
        | BuildingKind::ElectrolysisCell
        | BuildingKind::Bench
        | BuildingKind::Autoclave
        | BuildingKind::Cleanroom
        | BuildingKind::Hangar => &WORKSHOP,
        BuildingKind::Extractor => &EXTRACTOR,
        BuildingKind::Furnace => &FURNACE,
        BuildingKind::Assembler => &ASSEMBLER,
        BuildingKind::Crusher => &CRUSHER,
        BuildingKind::Mill => &MILL,
        _ => &[],
    }
}

/// Demi-dimensions d'un module posé (boîte au-dessus de son emplacement).
pub const MODULE_HALF: Vec3 = Vec3::new(0.35, 0.225, 0.35);

/// Positions locales des entrées, à rotation 0, dans l'ordre des ports (leur nombre est
/// celui de `BuildingKind::input_ports`). L'assembleur en a trois côte à côte à l'arrière.
pub fn input_ports(kind: BuildingKind) -> &'static [Vec3] {
    const FURNACE: [Vec3; 1] = [Vec3::new(0.0, 0.7, 1.5)];
    const STORAGE: [Vec3; 1] = [Vec3::new(0.0, 0.5, 1.0)];
    const HUB: [Vec3; 1] = [Vec3::new(0.0, 0.6, 1.5)];
    const ASSEMBLER: [Vec3; 3] = [
        Vec3::new(-0.9, 0.6, 1.5),
        Vec3::new(0.0, 0.6, 1.5),
        Vec3::new(0.9, 0.6, 1.5),
    ];
    const CRAFTER: [Vec3; 1] = [Vec3::new(0.0, 0.6, 1.5)];
    const BIOMASS: [Vec3; 1] = [Vec3::new(0.0, 0.5, 1.0)];
    // L'arrière de la centrale pompe l'eau : le charbon entre par l'avant, côté terre.
    const COAL: [Vec3; 1] = [Vec3::new(0.0, 0.6, -2.0)];
    const SPLITTER: [Vec3; 1] = [Vec3::new(0.0, 0.5, 1.0)];
    // Le fusionneur reçoit par l'arrière et les deux côtés.
    const MERGER: [Vec3; 3] = [
        Vec3::new(0.0, 0.5, 1.0),
        Vec3::new(-1.0, 0.5, 0.0),
        Vec3::new(1.0, 0.5, 0.0),
    ];
    // Machines à recettes : une, deux ou trois prises à l'arrière, selon leurs ingrédients.
    const TWO: [Vec3; 2] = [Vec3::new(-0.6, 0.6, 1.5), Vec3::new(0.6, 0.6, 1.5)];
    if let Some(crafter) = kind.crafter() {
        return match crafter.inputs() {
            0 => &[],
            1 => &CRAFTER,
            2 => &TWO,
            _ => &ASSEMBLER,
        };
    }
    match kind {
        BuildingKind::Splitter | BuildingKind::SmartSplitter => &SPLITTER,
        BuildingKind::Merger => &MERGER,
        BuildingKind::BiomassBurner => &BIOMASS,
        BuildingKind::CoalGenerator => &COAL,
        BuildingKind::Furnace => &FURNACE,
        BuildingKind::Storage => &STORAGE,
        BuildingKind::Hub => &HUB,
        _ => &[],
    }
}

/// Prise d'eau (repère local, rotation 0) des bâtiments qui pompent leur eau sur place :
/// ce point doit être dans l'eau.
pub fn water_intake(kind: BuildingKind) -> Option<Vec3> {
    match kind {
        BuildingKind::CoalGenerator => Some(Vec3::new(0.0, 0.0, 3.0)),
        BuildingKind::WaterIntake => Some(Vec3::new(0.0, 0.0, 2.0)),
        _ => None,
    }
}

/// Positions locales des prises de fluide, à rotation 0, dans l'ordre des prises (leur
/// nombre est celui de `BuildingKind::fluid_ports`). Ateliers : entrées sur le flanc gauche
/// (-X), sortie sur le flanc droit (+X). Pompe : à l'avant. Réservoir : un côté de chaque
/// flanc.
pub fn fluid_ports(kind: BuildingKind) -> Vec<Vec3> {
    match kind {
        BuildingKind::WaterIntake | BuildingKind::AirIntake => vec![Vec3::new(0.0, 0.7, -1.0)],
        BuildingKind::HeliumWell => vec![Vec3::new(0.0, 0.7, -1.5)],
        BuildingKind::FluidReservoir => {
            vec![Vec3::new(-1.5, 0.6, 0.0), Vec3::new(1.5, 0.6, 0.0)]
        }
        _ => {
            let Some(crafter) = kind.crafter() else {
                return Vec::new();
            };
            let half = dims(kind).half;
            let mut ports: Vec<Vec3> = match crafter.fluid_inputs() {
                0 => Vec::new(),
                1 => vec![Vec3::new(-half, 0.7, 0.0)],
                _ => vec![Vec3::new(-half, 0.7, -0.6), Vec3::new(-half, 0.7, 0.6)],
            };
            if crafter.fluid_output() {
                ports.push(Vec3::new(half, 0.7, 0.0));
            }
            ports
        }
    }
}

/// Un bâtiment posé dans le monde : tout ce qu'il faut pour l'afficher et le sauvegarder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlacedBuilding {
    pub kind: BuildingKind,
    pub x: f32,
    pub z: f32,
    /// Hauteur du plateau de la fondation, sur lequel repose la machine.
    pub base_y: f32,
    /// Bas de la fondation (sous le point le plus bas du terrain).
    pub foundation_bottom: f32,
    /// Orientation en quarts de tour (0 à 3) ; la face avant regarde vers -Z à 0.
    pub rotation: u8,
}

impl PlacedBuilding {
    pub fn dims(&self) -> Dims {
        dims(self.kind)
    }

    pub fn obstacle(&self) -> Obstacle {
        let Dims { half, height, .. } = self.dims();
        Obstacle::Rect {
            min_x: self.x - half,
            max_x: self.x + half,
            min_z: self.z - half,
            max_z: self.z + half,
            top: self.base_y + height,
        }
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        let Dims { half, height, .. } = self.dims();
        (
            Vec3::new(self.x - half, self.foundation_bottom, self.z - half),
            Vec3::new(self.x + half, self.base_y + height, self.z + half),
        )
    }

    /// Position dans le monde d'un point exprimé dans le repère du bâtiment.
    pub fn to_world(&self, local: Vec3) -> Vec3 {
        let rotation =
            Quat::from_rotation_y(f32::from(self.rotation) * std::f32::consts::FRAC_PI_2);
        Vec3::new(self.x, self.base_y, self.z) + rotation * local
    }

    /// Base (sur le toit) de l'emplacement de module `socket`, dans le monde.
    pub fn socket_world(&self, socket: u8) -> Option<Vec3> {
        module_sockets(self.kind)
            .get(usize::from(socket))
            .map(|p| self.to_world(*p))
    }

    pub fn output_world(&self, port: u8) -> Option<Vec3> {
        output_ports(self.kind)
            .get(usize::from(port))
            .map(|p| self.to_world(*p))
    }

    pub fn input_world(&self, port: u8) -> Option<Vec3> {
        input_ports(self.kind)
            .get(usize::from(port))
            .map(|p| self.to_world(*p))
    }

    /// Prise de fluide `port`, dans le monde.
    pub fn fluid_world(&self, port: u8) -> Option<Vec3> {
        fluid_ports(self.kind)
            .get(usize::from(port))
            .map(|p| self.to_world(*p))
    }

    /// Prise de fluide la plus proche de `aim`.
    pub fn nearest_fluid_port(&self, aim: Vec3) -> Option<u8> {
        fluid_ports(self.kind)
            .iter()
            .enumerate()
            .map(|(i, p)| (i as u8, self.to_world(*p).distance_squared(aim)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Point d'accroche des câbles électriques.
    pub fn cable_anchor(&self) -> Vec3 {
        Vec3::new(self.x, self.base_y + self.dims().cable_height, self.z)
    }

    /// Sommet : haut de la machine, ou dessus de la dalle pour une fondation.
    pub fn top(&self) -> f32 {
        self.base_y + self.dims().height
    }

    /// Les volumes se chevauchent-ils (se toucher est permis) ? Un bâtiment posé sur une
    /// fondation la touche par-dessus sans la chevaucher.
    fn overlaps(&self, other: &PlacedBuilding) -> bool {
        let (a, b) = (self.dims().half, other.dims().half);
        (self.x - other.x).abs() < a + b - 1e-3
            && (self.z - other.z).abs() < a + b - 1e-3
            && self.foundation_bottom < other.top() - 1e-3
            && other.foundation_bottom < self.top() - 1e-3
    }

    /// Le point (x, z) est-il sur cette emprise (bords compris, à 1 mm près) ?
    fn covers(&self, x: f32, z: f32) -> bool {
        let half = self.dims().half + 1e-3;
        (x - self.x).abs() <= half && (z - self.z).abs() <= half
    }
}

/// Tous les bâtiments posés, indexés par leur identifiant de simulation.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct PlacedBuildings {
    buildings: BTreeMap<BuildingId, PlacedBuilding>,
}

impl PlacedBuildings {
    pub fn insert(&mut self, id: BuildingId, building: PlacedBuilding) {
        self.buildings.insert(id, building);
    }

    pub fn remove(&mut self, id: BuildingId) -> Option<PlacedBuilding> {
        self.buildings.remove(&id)
    }

    pub fn get(&self, id: BuildingId) -> Option<&PlacedBuilding> {
        self.buildings.get(&id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (BuildingId, &PlacedBuilding)> {
        self.buildings.iter().map(|(id, b)| (*id, b))
    }

    pub fn obstacles(&self) -> impl Iterator<Item = Obstacle> + '_ {
        self.buildings.values().map(PlacedBuilding::obstacle)
    }

    /// Fondation touchée au point `hit` (sur son dessus ou ses côtés), s'il y en a une.
    pub fn foundation_hit(&self, hit: Vec3) -> Option<&PlacedBuilding> {
        self.buildings
            .values()
            .filter(|b| b.kind == BuildingKind::Foundation && b.covers(hit.x, hit.z))
            .filter(|b| (b.foundation_bottom - 0.15..=b.base_y + 0.15).contains(&hit.y))
            .max_by(|a, b| a.base_y.total_cmp(&b.base_y))
    }

    /// Une emprise carrée est-elle entièrement portée par des fondations dont le dessus est
    /// à la hauteur `top` ? On teste les coins et le centre : les fondations font 4 m et
    /// sont alignées, une emprise d'au plus 4 m touche au plus 4 cases, toutes vues.
    pub fn supports(&self, x: f32, z: f32, half: f32, top: f32) -> bool {
        let inset = half - 0.05;
        [
            (0.0, 0.0),
            (-inset, -inset),
            (-inset, inset),
            (inset, -inset),
            (inset, inset),
        ]
        .iter()
        .all(|&(ox, oz)| {
            self.buildings.values().any(|b| {
                b.kind == BuildingKind::Foundation
                    && (b.base_y - top).abs() < 0.01
                    && b.covers(x + ox, z + oz)
            })
        })
    }

    /// Bâtiments posés sur `id` (une fondation) : on ne peut pas la démonter dessous.
    pub fn resting_on(&self, id: BuildingId) -> usize {
        let Some(base) = self.get(id) else {
            return 0;
        };
        if base.kind != BuildingKind::Foundation {
            return 0;
        }
        self.buildings
            .iter()
            .filter(|(other, b)| {
                **other != id
                    && (b.foundation_bottom - base.base_y).abs() < 0.01
                    && (b.x - base.x).abs() < b.dims().half + base.dims().half - 1e-3
                    && (b.z - base.z).abs() < b.dims().half + base.dims().half - 1e-3
            })
            .count()
    }

    /// Retire les plantes sous les bâtiments posés (scène de démo, parties d'avant la
    /// végétation). Retourne leur nombre.
    pub fn clear_plants(&self, plants: &mut Vegetation) -> usize {
        self.buildings
            .values()
            .map(|b| {
                let h = b.dims().half;
                plants.clear_rect(b.x - h, b.x + h, b.z - h, b.z + h)
            })
            .sum()
    }

    /// Extrémités d'un convoyeur : de la sortie `from_port` de `from` à l'entrée `to_port`
    /// de `to`.
    pub fn conveyor_ends(
        &self,
        from: BuildingId,
        from_port: u8,
        to: BuildingId,
        to_port: u8,
    ) -> Option<(Vec3, Vec3)> {
        Some((
            self.get(from)?.output_world(from_port)?,
            self.get(to)?.input_world(to_port)?,
        ))
    }

    /// Extrémités d'une conduite.
    pub fn pipe_ends(&self, a: FluidPort, b: FluidPort) -> Option<(Vec3, Vec3)> {
        Some((
            self.get(a.building)?.fluid_world(a.port)?,
            self.get(b.building)?.fluid_world(b.port)?,
        ))
    }

    /// Première conduite touchée par un rayon (à moins de 35 cm de son axe).
    pub fn raycast_pipes(
        &self,
        sim: &SimWorld,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Option<(BuildingId, f32)> {
        sim.pipes()
            .filter_map(|(id, p)| {
                let [a, b] = p.ends();
                let (a, b) = self.pipe_ends(a, b)?;
                let (t, gap) = ray_segment(origin, direction, a, b);
                (gap <= 0.35 && t <= max_distance).then_some((id, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Premier convoyeur touché par un rayon (à moins de 40 cm de son axe).
    pub fn raycast_conveyors(
        &self,
        sim: &SimWorld,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Option<(BuildingId, f32)> {
        sim.conveyors()
            .filter_map(|(id, c)| {
                let (a, b) = self.conveyor_ends(c.from, c.from_port, c.to, c.to_port)?;
                let (t, gap) = ray_segment(origin, direction, a, b);
                (gap <= 0.4 && t <= max_distance).then_some((id, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Boîte englobante d'un module posé.
    pub fn module_bounds(&self, host: BuildingId, socket: u8) -> Option<(Vec3, Vec3)> {
        let base = self.get(host)?.socket_world(socket)?;
        let center = base + Vec3::Y * MODULE_HALF.y;
        Some((center - MODULE_HALF, center + MODULE_HALF))
    }

    /// Premier module touché par un rayon.
    pub fn raycast_modules(
        &self,
        sim: &SimWorld,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Option<(BuildingId, f32)> {
        sim.modules()
            .filter_map(|(id, m)| {
                let (min, max) = self.module_bounds(m.host, m.socket)?;
                ray_aabb(origin, direction, min, max).map(|t| (id, t))
            })
            .filter(|&(_, t)| t <= max_distance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Premier bâtiment touché par un rayon (`direction` normalisée).
    pub fn raycast(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Option<(BuildingId, f32)> {
        self.buildings
            .iter()
            .filter_map(|(id, b)| {
                let (min, max) = b.bounds();
                ray_aabb(origin, direction, min, max).map(|t| (*id, t))
            })
            .filter(|&(_, t)| t <= max_distance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementError {
    NoDeposit,
    NeedsHeliumWell,
    NoHeliumPocket,
    OnDeposit,
    Underwater,
    TooSteep,
    DepositOccupied,
    BlockedByRock,
    BlockedByPlant,
    NeedsWater,
    TooDeep,
    NotSupported,
    TerrainInTheWay,
    BlockedByBuilding,
    BlockedByPlayer,
}

impl PlacementError {
    pub fn message(self) -> &'static str {
        match self {
            PlacementError::NoDeposit => "un extracteur doit être posé sur un gisement",
            PlacementError::NeedsHeliumWell => {
                "c'est une poche de gaz hélié : pose un puits de gaz hélié"
            }
            PlacementError::NoHeliumPocket => {
                "un puits de gaz hélié doit être posé sur une poche de gaz hélié"
            }
            PlacementError::OnDeposit => "laisse les gisements libres pour les extracteurs",
            PlacementError::Underwater => "impossible de construire dans l'eau",
            PlacementError::TooSteep => {
                "terrain trop pentu (socle de plus de 2,5 m) : pose des fondations"
            }
            PlacementError::DepositOccupied => "ce site a déjà un extracteur ou un puits",
            PlacementError::BlockedByRock => "un rocher gêne : détruis-le d'abord",
            PlacementError::BlockedByPlant => {
                "de la végétation gêne : récolte-la d'abord (clic gauche)"
            }
            PlacementError::NeedsWater => {
                "la prise d'eau (arrière) doit plonger dans l'eau : pose-la au bord du rivage, dos à l'eau"
            }
            PlacementError::TooDeep => "eau trop profonde pour les pilotis (3 m au plus)",
            PlacementError::NotSupported => {
                "le bâtiment déborde : il doit reposer entièrement sur des fondations au même niveau"
            }
            PlacementError::TerrainInTheWay => {
                "le relief dépasse : empile d'abord une fondation, ou pose-la plus haut"
            }
            PlacementError::BlockedByBuilding => "un autre bâtiment occupe la place",
            PlacementError::BlockedByPlayer => "tu es sur l'emplacement : recule",
        }
    }
}

/// Où et comment le bâtiment serait posé. Toujours calculé, même si la pose est refusée,
/// pour afficher le fantôme au bon endroit.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacementPreview {
    pub building: PlacedBuilding,
    /// Gisement visé, si le point visé est dans sa zone.
    pub deposit: Option<DepositId>,
    /// Nombre de bâtiments auxquels il serait relié électriquement.
    pub connections: usize,
    pub result: Result<(), PlacementError>,
}

/// Distance le long du rayon et écart minimal entre un rayon et un segment [a, b].
fn ray_segment(origin: Vec3, direction: Vec3, a: Vec3, b: Vec3) -> (f32, f32) {
    let segment = b - a;
    let w = origin - a;
    let (aa, ab, bb) = (
        direction.dot(direction),
        direction.dot(segment),
        segment.dot(segment),
    );
    let (aw, bw) = (direction.dot(w), segment.dot(w));
    let denominator = aa * bb - ab * ab;
    // Paramètre sur le segment (0..1) du point le plus proche, puis sur le rayon (≥ 0).
    let s = if denominator.abs() < 1e-6 {
        0.0
    } else {
        ((aa * bw - ab * aw) / denominator).clamp(0.0, 1.0)
    };
    let t = ((ab * s - aw) / aa).max(0.0);
    let gap = (origin + direction * t).distance(a + segment * s);
    (t, gap)
}

/// Aperçu d'un module en cours de pose sur une machine.
#[derive(Debug, Clone, PartialEq)]
pub struct ModulePreview {
    pub host: BuildingId,
    pub socket: u8,
    /// Base du module (sur le toit), dans le monde.
    pub position: Vec3,
    pub result: Result<(), ModuleError>,
}

/// Évalue la pose d'un module sur la machine `host`, visée au point `hit` :
/// l'emplacement libre le plus proche du point visé est choisi.
pub fn preview_module(
    kind: ModuleKind,
    host: BuildingId,
    hit: Vec3,
    sim: &SimWorld,
    placed: &PlacedBuildings,
) -> Option<ModulePreview> {
    let building = placed.get(host)?;
    let sockets = module_sockets(building.kind);
    if sockets.is_empty() {
        return Some(ModulePreview {
            host,
            socket: 0,
            position: hit,
            result: Err(ModuleError::Incompatible),
        });
    }
    let distance = |s: u8| {
        building
            .socket_world(s)
            .map_or(f32::MAX, |p| p.distance(hit))
    };
    let free: Vec<u8> = (0..sockets.len() as u8)
        .filter(|&s| sim.check_module(host, s, kind).is_ok())
        .collect();
    let (socket, result) = match free
        .iter()
        .copied()
        .min_by(|a, b| distance(*a).total_cmp(&distance(*b)))
    {
        Some(socket) => (socket, Ok(())),
        None => (0, Err(ModuleError::NoSuchSocket)),
    };
    Some(ModulePreview {
        host,
        socket,
        position: building.socket_world(socket).unwrap_or(hit),
        result,
    })
}

/// Problème empêchant la pose d'un convoyeur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConveyorIssue {
    /// Pas encore de destination visée.
    NoTarget,
    Rule(ConveyorError),
    /// Le tapis droit passerait sous le terrain.
    ThroughTerrain,
}

impl ConveyorIssue {
    pub fn message(self) -> &'static str {
        match self {
            ConveyorIssue::NoTarget => "vise l'entrée (bloc bleu) d'un autre bâtiment",
            ConveyorIssue::Rule(error) => error.message(),
            ConveyorIssue::ThroughTerrain => "le tapis traverserait le relief",
        }
    }
}

/// Aperçu d'un convoyeur en cours de pose.
#[derive(Debug, Clone, PartialEq)]
pub struct ConveyorPreview {
    pub from: BuildingId,
    /// Sortie choisie sur `from` : la libre la plus proche de l'arrivée.
    pub from_port: u8,
    pub to: Option<BuildingId>,
    /// Entrée choisie sur `to` : la plus proche du point visé parmi les libres.
    pub to_port: u8,
    pub start: Vec3,
    pub end: Vec3,
    pub result: Result<(), ConveyorIssue>,
}

/// Évalue un convoyeur partant de la sortie de `from`, vers le bâtiment visé `to`
/// (ou, à défaut, vers le point visé `aim`, pour l'aperçu).
pub fn preview_conveyor(
    from: BuildingId,
    to: Option<BuildingId>,
    aim: Vec3,
    sim: &SimWorld,
    placed: &PlacedBuildings,
    field: &HeightField,
) -> Option<ConveyorPreview> {
    let source = placed.get(from)?;
    let target = to.and_then(|id| Some((id, placed.get(id)?)));
    let to_port = target.map_or(0, |(id, building)| nearest_input(id, building, aim, sim));
    let end = target
        .and_then(|(_, building)| building.input_world(to_port))
        .unwrap_or(aim);
    // Sortie libre la plus proche de l'arrivée (le répartiteur en a trois).
    let from_port = (0..source.kind.output_ports())
        .filter(|&port| sim.output_port_free(from, port))
        .filter_map(|port| Some((port, source.output_world(port)?.distance_squared(end))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |(port, _)| port);
    let start = source.output_world(from_port)?;
    let result = match to {
        None => Err(ConveyorIssue::NoTarget),
        Some(to) => {
            let length = start.distance(end);
            sim.check_conveyor(from, from_port, to, to_port, length)
                .map_err(ConveyorIssue::Rule)
                .and_then(|()| {
                    if passes_above_terrain(start, end, field) {
                        Ok(())
                    } else {
                        Err(ConveyorIssue::ThroughTerrain)
                    }
                })
        }
    };
    Some(ConveyorPreview {
        from,
        from_port,
        to,
        to_port,
        start,
        end,
        result,
    })
}

/// Problème empêchant la pose d'une conduite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipeIssue {
    /// Pas encore de prise d'arrivée visée.
    NoTarget,
    Rule(PipeError),
    ThroughTerrain,
}

impl PipeIssue {
    pub fn message(self) -> String {
        match self {
            PipeIssue::NoTarget => "vise la prise de fluide (bloc vert) d'un autre bâtiment".into(),
            PipeIssue::Rule(error) => error.message(),
            PipeIssue::ThroughTerrain => "la conduite traverserait le relief".into(),
        }
    }
}

/// Aperçu d'une conduite en cours de pose.
#[derive(Debug, Clone, PartialEq)]
pub struct PipePreview {
    pub from: FluidPort,
    pub to: Option<FluidPort>,
    pub start: Vec3,
    pub end: Vec3,
    pub result: Result<(), PipeIssue>,
}

/// Évalue une conduite partant de la prise `from`, vers la prise la plus proche du point
/// visé sur le bâtiment `to` (ou, à défaut, vers le point `aim`, pour l'aperçu).
pub fn preview_pipe(
    from: FluidPort,
    to: Option<BuildingId>,
    aim: Vec3,
    sim: &SimWorld,
    placed: &PlacedBuildings,
    field: &HeightField,
) -> Option<PipePreview> {
    let start = placed.get(from.building)?.fluid_world(from.port)?;
    let target = to.and_then(|id| {
        let building = placed.get(id)?;
        let port = building.nearest_fluid_port(aim)?;
        Some((
            FluidPort { building: id, port },
            building.fluid_world(port)?,
        ))
    });
    let end = target.map_or(aim, |(_, at)| at);
    let result = match (to, target) {
        (None, _) => Err(PipeIssue::NoTarget),
        (Some(_), None) => Err(PipeIssue::Rule(PipeError::NoSuchPort)),
        (Some(_), Some((port, _))) => sim
            .check_pipe(from, port, start.distance(end))
            .map_err(PipeIssue::Rule)
            .and_then(|()| {
                if passes_above_terrain(start, end, field) {
                    Ok(())
                } else {
                    Err(PipeIssue::ThroughTerrain)
                }
            }),
    };
    Some(PipePreview {
        from,
        to: target.map(|(port, _)| port),
        start,
        end,
        result,
    })
}

/// Entrée libre de `building` la plus proche de `aim` (la première s'il n'y en a aucune de
/// libre : la règle `InputTaken` le signalera).
fn nearest_input(id: BuildingId, building: &PlacedBuilding, aim: Vec3, sim: &SimWorld) -> u8 {
    (0..building.kind.input_ports())
        .filter(|&port| sim.input_free(id, port))
        .filter_map(|port| Some((port, building.input_world(port)?.distance_squared(aim))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |(port, _)| port)
}

/// Le segment reste-t-il au-dessus du sol (à 5 cm près), échantillonné tous les 50 cm ?
pub fn passes_above_terrain(start: Vec3, end: Vec3, field: &HeightField) -> bool {
    let steps = (start.distance(end) / 0.5).ceil().max(1.0) as usize;
    (0..=steps).all(|k| {
        let p = start.lerp(end, k as f32 / steps as f32);
        p.y >= field.height_at(p.x, p.z) - 0.05
    })
}

/// Plateau et bas de la fondation pour une emprise carrée centrée en (x, z).
/// Retourne aussi le dénivelé de l'emprise.
pub fn foundation(field: &HeightField, x: f32, z: f32, half: f32) -> (f32, f32, f32) {
    let samples = [-half, 0.0, half].into_iter().flat_map(|ox| {
        [-half, 0.0, half]
            .into_iter()
            .map(move |oz| field.height_at(x + ox, z + oz))
    });
    let (lo, hi) = samples.fold((f32::MAX, f32::MIN), |(lo, hi), h| (lo.min(h), hi.max(h)));
    (hi + 0.05, lo - 0.3, hi - lo)
}

/// Tout ce dont la validation a besoin pour juger d'une pose.
pub struct PlacementContext<'a> {
    pub field: &'a HeightField,
    pub deposits: &'a DepositField,
    pub rocks: &'a RockField,
    pub plants: &'a Vegetation,
    pub sim: &'a SimWorld,
    pub placed: &'a PlacedBuildings,
    /// Position et rayon du joueur.
    pub player: (Vec3, f32),
}

/// Où se poserait le bâtiment, avant de juger la pose.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Footing {
    /// Sur le terrain, avec un socle automatique.
    Ground,
    /// À plat sur des fondations dont le dessus est à cette hauteur.
    OnFoundation(f32),
    /// Fondation empilée sur une autre.
    Stacked,
    /// Fondation posée à côté d'une autre, au même niveau.
    Beside(f32),
}

/// Centre de la case de fondation (grille mondiale de 4 m) qui contient `v`.
pub fn foundation_cell(v: f32) -> f32 {
    (v / FOUNDATION_CELL_M).floor() * FOUNDATION_CELL_M + FOUNDATION_CELL_M / 2.0
}

/// Dessus d'une fondation posée sur le terrain : au-dessus du point le plus haut de son
/// emprise, arrondi au demi-mètre (des dalles voisines s'alignent), et hors de l'eau.
fn ground_slab_top(field: &HeightField, x: f32, z: f32) -> (f32, f32) {
    let (plateau, bottom, _) = foundation(field, x, z, FOUNDATION_CELL_M / 2.0);
    let top = (plateau / FOUNDATION_LEVEL_M).ceil() * FOUNDATION_LEVEL_M;
    (top.max(FOUNDATION_LEVEL_M), bottom)
}

/// Évalue la pose d'un bâtiment de type `kind` visé au point `aim` (terrain, ou dessus et
/// côtés d'une fondation).
pub fn preview(
    kind: BuildingKind,
    aim: Vec3,
    rotation: u8,
    ctx: &PlacementContext,
) -> PlacementPreview {
    let half = dims(kind).half;
    let intake = water_intake(kind);
    // Fondation visée : celle dont l'emprise contient le point, à sa hauteur.
    let aimed = ctx.placed.foundation_hit(aim);
    let deposit = ctx.deposits.find_at(aim.x, aim.z);

    let (x, z, base_y, foundation_bottom, footing) = if kind == BuildingKind::Foundation {
        match aimed {
            Some(f) if aim.y >= f.base_y - 0.15 => (
                f.x,
                f.z,
                f.base_y + FOUNDATION_STACK_M,
                f.base_y,
                Footing::Stacked,
            ),
            Some(f) => {
                // Côté visé : la case voisine dans cette direction, au même niveau.
                let (dx, dz) = (aim.x - f.x, aim.z - f.z);
                let (x, z) = if dx.abs() >= dz.abs() {
                    (f.x + FOUNDATION_CELL_M * dx.signum(), f.z)
                } else {
                    (f.x, f.z + FOUNDATION_CELL_M * dz.signum())
                };
                let (_, bottom, _) = foundation(ctx.field, x, z, half);
                (x, z, f.base_y, bottom, Footing::Beside(f.base_y))
            }
            None => {
                let (x, z) = (foundation_cell(aim.x), foundation_cell(aim.z));
                let (top, bottom) = ground_slab_top(ctx.field, x, z);
                (x, z, top, bottom, Footing::Ground)
            }
        }
    } else {
        let (x, z) = match (kind, deposit) {
            (BuildingKind::Extractor, Some(d)) if aimed.is_none() && !d.kind.is_gas_pocket() => {
                (d.x, d.z)
            }
            (BuildingKind::HeliumWell, Some(d)) if aimed.is_none() && d.kind.is_gas_pocket() => {
                (d.x, d.z)
            }
            _ => (
                (aim.x / GRID_M).round() * GRID_M,
                (aim.z / GRID_M).round() * GRID_M,
            ),
        };
        match aimed {
            Some(f) => (x, z, f.base_y, f.base_y, Footing::OnFoundation(f.base_y)),
            None => {
                let (mut base_y, bottom, _) = foundation(ctx.field, x, z, half);
                if intake.is_some() {
                    // Sur pilotis : le plateau reste au-dessus de la mer.
                    base_y = base_y.max(DECK_ABOVE_SEA_M);
                }
                (x, z, base_y, bottom, Footing::Ground)
            }
        }
    };
    let building = PlacedBuilding {
        kind,
        x,
        z,
        base_y,
        foundation_bottom,
        rotation: rotation % 4,
    };

    let footprint = building.obstacle();
    let (player_pos, player_radius) = ctx.player;
    let touches_deposit = ctx
        .deposits
        .all()
        .iter()
        .any(|d| footprint.overlaps_circle(d.x, d.z, d.radius));
    let center_ground = ctx.field.height_at(x, z);
    let (plateau, _, unevenness) = foundation(ctx.field, x, z, half);
    let intake_dry = intake.is_some_and(|local| {
        let p = building.to_world(local);
        ctx.field.height_at(p.x, p.z) >= -INTAKE_MIN_DEPTH_M
    });
    let on_slab = matches!(footing, Footing::OnFoundation(_) | Footing::Stacked);
    let pier = intake.is_some() || kind == BuildingKind::Foundation;
    // Hauteur du socle (ou des pilotis) sous le plateau.
    let support = base_y - (foundation_bottom + 0.3);
    let max_support = if kind == BuildingKind::Foundation {
        MAX_SLAB_SUPPORT_M
    } else if intake.is_some() {
        MAX_PIER_M
    } else {
        MAX_FOUNDATION_M
    };
    let (min_x, max_x, min_z, max_z) = (x - half, x + half, z - half, z + half);
    let on_site = matches!(kind, BuildingKind::Extractor | BuildingKind::HeliumWell);
    let result = if let Footing::OnFoundation(top) = footing
        && !ctx.placed.supports(x, z, half, top)
    {
        Err(PlacementError::NotSupported)
    } else if !on_slab && !pier && center_ground < 0.0 {
        Err(PlacementError::Underwater)
    } else if !on_slab && pier && center_ground < -MAX_PIER_DEPTH_M {
        Err(PlacementError::TooDeep)
    } else if intake_dry {
        Err(PlacementError::NeedsWater)
    } else if kind == BuildingKind::Extractor && (deposit.is_none() || on_slab) {
        Err(PlacementError::NoDeposit)
    } else if kind == BuildingKind::Extractor && deposit.is_some_and(|d| d.kind.is_gas_pocket()) {
        Err(PlacementError::NeedsHeliumWell)
    } else if kind == BuildingKind::HeliumWell
        && (on_slab || !deposit.is_some_and(|d| d.kind.is_gas_pocket()))
    {
        Err(PlacementError::NoHeliumPocket)
    } else if !on_site && !on_slab && touches_deposit {
        Err(PlacementError::OnDeposit)
    } else if matches!(footing, Footing::Beside(top) if plateau > top + 0.01) {
        Err(PlacementError::TerrainInTheWay)
    } else if !on_slab
        && if pier {
            support > max_support
        } else {
            unevenness > MAX_FOUNDATION_M
        }
    {
        Err(PlacementError::TooSteep)
    } else if deposit.is_some_and(|d| on_site && ctx.sim.extractor_on(d.id).is_some()) {
        Err(PlacementError::DepositOccupied)
    } else if ctx.placed.iter().any(|(_, other)| building.overlaps(other)) {
        Err(PlacementError::BlockedByBuilding)
    } else if !on_slab
        && ctx
            .rocks
            .near(
                (min_x + max_x) / 2.0,
                (min_z + max_z) / 2.0,
                (max_x - min_x).max(max_z - min_z),
            )
            .any(|r| footprint.overlaps_circle(r.x, r.z, r.radius))
    {
        Err(PlacementError::BlockedByRock)
    } else if !on_slab && ctx.plants.blocks_rect(min_x, max_x, min_z, max_z) {
        Err(PlacementError::BlockedByPlant)
    } else if footprint.overlaps_circle(player_pos.x, player_pos.z, player_radius)
        && player_pos.y < building.top() + 1.0
    {
        Err(PlacementError::BlockedByPlayer)
    } else {
        Ok(())
    };

    PlacementPreview {
        connections: connections(kind, x, z, ctx.sim),
        deposit: deposit.map(|d| d.id),
        building,
        result,
    }
}

/// Nombre de bâtiments existants qui seraient reliés à un nouveau bâtiment posé en (x, z) :
/// tout bâtiment à portée pour un poteau, les poteaux à portée pour une machine.
pub fn connections(kind: BuildingKind, x: f32, z: f32, sim: &SimWorld) -> usize {
    let range_sq = POLE_RANGE_M * POLE_RANGE_M;
    if !kind.is_power_node() {
        return 0;
    }
    sim.buildings()
        .filter(|(_, b)| b.machine.kind().is_power_node())
        .filter(|(_, b)| kind == BuildingKind::Pole || b.machine.kind() == BuildingKind::Pole)
        .filter(|(_, b)| {
            let (dx, dz) = (b.x - x, b.z - z);
            dx * dx + dz * dz <= range_sq
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::deposits::{DepositConfig, ResourceKind};
    use crate::world::generation::{WorldGenConfig, WorldSeed};
    use crate::world::rocks::RockConfig;

    struct World {
        field: HeightField,
        rocks: RockField,
        deposits: DepositField,
        /// Vide sauf dans les tests de végétation : seules les règles testées comptent.
        plants: Vegetation,
        sim: SimWorld,
        placed: PlacedBuildings,
    }

    fn world() -> World {
        let seed = WorldSeed(42);
        let field = HeightField::generate(seed, &WorldGenConfig::default());
        let rocks = RockField::generate(seed, &field, &RockConfig::default());
        let deposits = DepositField::generate(seed, &field, &rocks, &DepositConfig::default());
        World {
            field,
            rocks,
            deposits,
            plants: Vegetation::default(),
            sim: SimWorld::default(),
            placed: PlacedBuildings::default(),
        }
    }

    const FAR: (Vec3, f32) = (Vec3::new(10_000.0, 0.0, 10_000.0), 0.3);

    fn try_place(
        w: &World,
        kind: BuildingKind,
        aim: Vec3,
        player: (Vec3, f32),
    ) -> PlacementPreview {
        let ctx = PlacementContext {
            field: &w.field,
            deposits: &w.deposits,
            rocks: &w.rocks,
            plants: &w.plants,
            sim: &w.sim,
            placed: &w.placed,
            player,
        };
        preview(kind, aim, 0, &ctx)
    }

    fn try_place_turned(
        w: &World,
        kind: BuildingKind,
        aim: Vec3,
        rotation: u8,
    ) -> PlacementPreview {
        let ctx = PlacementContext {
            field: &w.field,
            deposits: &w.deposits,
            rocks: &w.rocks,
            plants: &w.plants,
            sim: &w.sim,
            placed: &w.placed,
            player: FAR,
        };
        preview(kind, aim, rotation, &ctx)
    }

    /// Premier point du rivage (sol entre -1,5 et 1,5 m : les côtes sont en pente douce, la
    /// centrale a souvent les pieds dans l'eau ; eau 3 m plus loin vers +Z, terre 3 m vers
    /// -Z) où elle se pose.
    fn shore(w: &World) -> Vec3 {
        let half = w.field.config().half_size() - 10.0;
        (0..)
            .map(|i| (i % 200, i / 200))
            .take(200 * 200)
            .map(|(i, j)| (i as f32 * 2.5 - half, j as f32 * 2.5 - half))
            .filter(|&(x, z)| x < half && z < half)
            .map(|(x, z)| Vec3::new(x, w.field.height_at(x, z), z))
            .find(|p| {
                (-1.5..1.5).contains(&p.y)
                    && w.field.height_at(p.x, p.z + 3.0) < -0.6
                    && w.field.height_at(p.x, p.z - 3.0) > 0.0
                    && {
                        let t = try_place_turned(w, BuildingKind::CoalGenerator, *p, 0);
                        t.result.is_ok()
                    }
            })
            .expect("un rivage constructible")
    }

    #[test]
    fn coal_generator_pumps_its_water_behind_it() {
        let w = world();
        let at = shore(&w);
        let ok = try_place_turned(&w, BuildingKind::CoalGenerator, at, 0);
        assert_eq!(ok.result, Ok(()));
        assert!(ok.building.base_y >= DECK_ABOVE_SEA_M);
        // Dos à la terre : la prise d'eau est au sec.
        let turned = try_place_turned(&w, BuildingKind::CoalGenerator, at, 2);
        assert_eq!(turned.result, Err(PlacementError::NeedsWater));
        // Loin de l'eau, pareil ; et les autres bâtiments restent interdits dans l'eau.
        let inland = try_place(&w, BuildingKind::CoalGenerator, spawn_aim(&w), FAR);
        assert_eq!(inland.result, Err(PlacementError::NeedsWater));
        let wet = at + Vec3::new(0.0, 0.0, 3.0);
        let furnace = try_place(&w, BuildingKind::Furnace, wet, FAR);
        assert_eq!(furnace.result, Err(PlacementError::Underwater));
    }

    #[test]
    fn coal_generator_cannot_stand_in_deep_water() {
        let w = world();
        let half = w.field.config().half_size() - 10.0;
        let deep = (0..400)
            .map(|i| Vec3::new(i as f32 - half, 0.0, -half))
            .find(|p| w.field.height_at(p.x, p.z) < -6.0)
            .expect("de l'eau profonde au bord de la carte");
        let p = try_place(&w, BuildingKind::CoalGenerator, deep, FAR);
        assert_eq!(p.result, Err(PlacementError::TooDeep));
    }

    /// Valide un aperçu et l'ajoute au monde.
    fn put(w: &mut World, p: &PlacementPreview) -> BuildingId {
        assert_eq!(p.result, Ok(()), "{:?}", p.building);
        let b = &p.building;
        let id = w.sim.add_building(b.kind, b.x, b.z).unwrap();
        w.placed.insert(id, b.clone());
        id
    }

    #[test]
    fn foundations_snap_to_a_4m_grid_and_half_metre_levels() {
        let w = world();
        let aim = spawn_aim(&w);
        let p = try_place(&w, BuildingKind::Foundation, aim, FAR);
        assert_eq!(p.result, Ok(()));
        let b = &p.building;
        assert_eq!(((b.x - 2.0) % 4.0, (b.z - 2.0) % 4.0), (0.0, 0.0));
        assert!(b.covers(aim.x, aim.z));
        assert_eq!(b.base_y % FOUNDATION_LEVEL_M, 0.0);
        for (ox, oz) in [(-2.0, -2.0), (2.0, 2.0), (0.0, 0.0), (2.0, -2.0)] {
            assert!(w.field.height_at(b.x + ox, b.z + oz) < b.base_y);
        }
    }

    #[test]
    fn aiming_a_side_extends_and_aiming_the_top_stacks() {
        let mut w = world();
        let first = try_place(&w, BuildingKind::Foundation, spawn_aim(&w), FAR);
        put(&mut w, &first);
        let f = first.building.clone();
        // Côté +X, un peu sous le dessus : la case voisine, au même niveau.
        let side = Vec3::new(f.x + 2.0, f.base_y - 0.3, f.z + 0.5);
        let next = try_place(&w, BuildingKind::Foundation, side, FAR);
        assert_eq!((next.building.x, next.building.z), (f.x + 4.0, f.z));
        assert_eq!(next.building.base_y, f.base_y);
        // Dessus : empilée, un mètre plus haut, posée sur la première.
        let top = Vec3::new(f.x + 0.5, f.base_y, f.z - 0.5);
        let stacked = try_place(&w, BuildingKind::Foundation, top, FAR);
        assert_eq!(stacked.result, Ok(()));
        assert_eq!((stacked.building.x, stacked.building.z), (f.x, f.z));
        assert_eq!(stacked.building.base_y, f.base_y + FOUNDATION_STACK_M);
        assert_eq!(stacked.building.foundation_bottom, f.base_y);
        // Un four posé au sol juste à côté, qui mordrait sur la dalle : refusé.
        let (gx, gz) = (f.x + 3.0, f.z);
        let ground = Vec3::new(gx, w.field.height_at(gx, gz), gz);
        let furnace = try_place(&w, BuildingKind::Furnace, ground, FAR);
        assert_eq!(furnace.result, Err(PlacementError::BlockedByBuilding));
    }

    #[test]
    fn buildings_sit_flat_on_foundations_and_must_not_overhang() {
        let mut w = world();
        let first = try_place(&w, BuildingKind::Foundation, spawn_aim(&w), FAR);
        let f = first.building.clone();
        let base = put(&mut w, &first);
        // Un four (3 × 3 m) au centre d'une dalle de 4 m : posé à plat, sans socle.
        let on_top = Vec3::new(f.x, f.base_y, f.z);
        let furnace = try_place(&w, BuildingKind::Furnace, on_top, FAR);
        assert_eq!(furnace.result, Ok(()));
        assert_eq!(furnace.building.base_y, f.base_y);
        assert_eq!(furnace.building.foundation_bottom, f.base_y);
        // Décalé de 1 m, il déborde de la dalle seule…
        let edge = Vec3::new(f.x + 1.2, f.base_y, f.z);
        let overhang = try_place(&w, BuildingKind::Furnace, edge, FAR);
        assert_eq!(overhang.result, Err(PlacementError::NotSupported));
        // … mais pas si une dalle voisine au même niveau le porte.
        let side = Vec3::new(f.x + 2.0, f.base_y - 0.3, f.z);
        let neighbour = try_place(&w, BuildingKind::Foundation, side, FAR);
        if neighbour.result.is_ok() {
            put(&mut w, &neighbour);
            let spans = try_place(&w, BuildingKind::Furnace, edge, FAR);
            assert_eq!(spans.result, Ok(()));
        }
        // Une fois le four posé, la dalle ne se démonte plus.
        assert_eq!(w.placed.resting_on(base), 0);
        put(&mut w, &furnace);
        assert_eq!(w.placed.resting_on(base), 1);
    }

    #[test]
    fn foundations_can_stand_in_shallow_water_but_not_on_deposits() {
        let w = world();
        let at = shore(&w);
        let wet = Vec3::new(at.x, 0.0, at.z + 4.0);
        let pier = try_place(&w, BuildingKind::Foundation, wet, FAR);
        if w.field.height_at(pier.building.x, pier.building.z) >= -MAX_PIER_DEPTH_M {
            assert_ne!(pier.result, Err(PlacementError::Underwater));
            assert!(pier.building.base_y >= FOUNDATION_LEVEL_M);
        }
        let on_deposit = try_place(&w, BuildingKind::Foundation, starter_aim(&w), FAR);
        assert_eq!(on_deposit.result, Err(PlacementError::OnDeposit));
    }

    #[test]
    fn plants_block_buildings_until_harvested() {
        let mut w = world();
        w.plants = Vegetation::generate(
            WorldSeed(42),
            &w.field,
            &w.rocks,
            &w.deposits,
            &crate::world::vegetation::VegetationConfig::default(),
        );
        let tree = w
            .plants
            .all()
            .iter()
            .find(|p| p.kind() == crate::world::vegetation::PlantKind::Tree)
            .unwrap()
            .clone();
        let aim = Vec3::new(tree.x, tree.base, tree.z);
        let blocked = try_place(&w, BuildingKind::Storage, aim, FAR);
        assert_eq!(blocked.result, Err(PlacementError::BlockedByPlant));
        let b = &blocked.building;
        let h = b.dims().half;
        w.plants.clear_rect(b.x - h, b.x + h, b.z - h, b.z + h);
        let cleared = try_place(&w, BuildingKind::Storage, aim, FAR);
        assert_ne!(cleared.result, Err(PlacementError::BlockedByPlant));
    }

    fn starter_aim(w: &World) -> Vec3 {
        let d = w.deposits.get(w.deposits.starter().unwrap()).unwrap();
        // Visé un peu à côté du centre : l'extracteur doit quand même s'y aligner.
        Vec3::new(d.x + 1.2, w.field.height_at(d.x + 1.2, d.z), d.z)
    }

    fn spawn_aim(w: &World) -> Vec3 {
        let (x, z) = w.field.find_spawn().unwrap();
        Vec3::new(x + 0.4, w.field.height_at(x, z), z - 0.3)
    }

    #[test]
    fn extractor_snaps_to_the_deposit_center() {
        let w = world();
        let d = w.deposits.get(w.deposits.starter().unwrap()).unwrap();
        let p = try_place(&w, BuildingKind::Extractor, starter_aim(&w), FAR);
        assert_eq!(p.result, Ok(()));
        assert_eq!((p.building.x, p.building.z), (d.x, d.z));
        assert_eq!(p.deposit, Some(d.id));
    }

    #[test]
    fn foundation_reaches_from_below_the_lowest_to_above_the_highest_point() {
        let w = world();
        let p = try_place(&w, BuildingKind::Extractor, starter_aim(&w), FAR);
        let b = &p.building;
        for (ox, oz) in [(-1.5, -1.5), (1.5, 1.5), (0.0, 0.0), (-1.5, 1.5)] {
            let h = w.field.height_at(b.x + ox, b.z + oz);
            assert!(b.foundation_bottom < h && h < b.base_y);
        }
    }

    #[test]
    fn extractor_is_refused_off_deposit_and_others_on_deposits() {
        let w = world();
        let off = try_place(&w, BuildingKind::Extractor, spawn_aim(&w), FAR);
        assert_eq!(off.result, Err(PlacementError::NoDeposit));
        assert_eq!(off.building.x, off.building.x.round(), "calé sur la grille");

        let generator = try_place(&w, BuildingKind::Generator, spawn_aim(&w), FAR);
        assert_eq!(generator.result, Ok(()));
        let on_deposit = try_place(&w, BuildingKind::Furnace, starter_aim(&w), FAR);
        assert_eq!(on_deposit.result, Err(PlacementError::OnDeposit));
    }

    #[test]
    fn refused_on_an_occupied_deposit_on_the_player_or_on_a_building() {
        let mut w = world();
        let aim = starter_aim(&w);
        let d = w
            .deposits
            .get(w.deposits.starter().unwrap())
            .unwrap()
            .clone();
        let on_player = try_place(
            &w,
            BuildingKind::Extractor,
            aim,
            (Vec3::new(d.x, 0.0, d.z), 0.3),
        );
        assert_eq!(on_player.result, Err(PlacementError::BlockedByPlayer));

        w.sim.add_extractor(&d);
        assert_eq!(
            try_place(&w, BuildingKind::Extractor, aim, FAR).result,
            Err(PlacementError::DepositOccupied)
        );

        let generator = try_place(&w, BuildingKind::Generator, spawn_aim(&w), FAR);
        w.placed.insert(BuildingId(99), generator.building.clone());
        let overlap = try_place(&w, BuildingKind::Pole, spawn_aim(&w) + Vec3::X, FAR);
        assert_eq!(overlap.result, Err(PlacementError::BlockedByBuilding));
    }

    #[test]
    fn poles_report_their_future_connections() {
        let mut w = world();
        let aim = spawn_aim(&w);
        w.sim.add_building(BuildingKind::Generator, aim.x, aim.z);
        w.sim
            .add_building(BuildingKind::Generator, aim.x + 50.0, aim.z);
        // Un poteau à 6 m du premier générateur s'y relie ; l'autre est trop loin.
        let pole = try_place(&w, BuildingKind::Pole, aim + Vec3::new(6.0, 0.0, 0.0), FAR);
        assert_eq!(pole.connections, 1);
        // Une machine ne se relie qu'aux poteaux : aucun pour l'instant.
        assert_eq!(
            connections(BuildingKind::Furnace, aim.x + 6.0, aim.z, &w.sim),
            0
        );
        // Le coffre ne fait pas partie du réseau : il n'est pas compté.
        w.sim
            .add_building(BuildingKind::Storage, aim.x + 6.0, aim.z + 3.0);
        let pole = try_place(&w, BuildingKind::Pole, aim + Vec3::new(6.0, 0.0, 0.0), FAR);
        assert_eq!(pole.connections, 1);
    }

    #[test]
    fn ports_turn_with_the_building() {
        let mut furnace = PlacedBuilding {
            kind: BuildingKind::Furnace,
            x: 10.0,
            z: 0.0,
            base_y: 2.0,
            foundation_bottom: 1.0,
            rotation: 0,
        };
        assert_eq!(furnace.output_world(0), Some(Vec3::new(10.0, 2.7, -1.5)));
        furnace.rotation = 2; // demi-tour : la sortie passe au sud
        let out = furnace.output_world(0).unwrap();
        assert!(out.abs_diff_eq(Vec3::new(10.0, 2.7, 1.5), 1e-5), "{out}");
        for kind in BuildingKind::ALL {
            assert_eq!(
                output_ports(kind).len(),
                usize::from(kind.output_ports()),
                "{kind:?}"
            );
        }
    }

    /// Un bâtiment qui a une entrée et une sortie les porte sur des faces opposées :
    /// entrées à l'arrière (+Z), sortie à l'avant (-Z), sur le bord de l'emprise. Le
    /// répartiteur et le fusionneur ont en plus des ports sur les côtés.
    #[test]
    fn inputs_and_output_are_on_opposite_faces() {
        let on_edge = |p: &Vec3, half: f32| {
            ((p.x.abs() - half).abs() < 0.01 && p.z.abs() < half)
                || ((p.z.abs() - half).abs() < 0.01 && p.x.abs() < half)
        };
        for kind in [BuildingKind::Splitter, BuildingKind::Merger] {
            let half = dims(kind).half;
            for p in input_ports(kind).iter().chain(output_ports(kind)) {
                assert!(on_edge(p, half), "{kind:?} {p}");
            }
            assert!((input_ports(kind)[0].z - half).abs() < 0.01, "arrière");
            assert!((output_ports(kind)[0].z + half).abs() < 0.01, "avant");
        }
        let routers = [BuildingKind::Splitter, BuildingKind::Merger];
        for kind in BuildingKind::ALL
            .into_iter()
            .filter(|k| !routers.contains(k))
        {
            let half = dims(kind).half;
            assert_eq!(
                input_ports(kind).len(),
                usize::from(kind.input_ports()),
                "{kind:?}"
            );
            // La centrale à charbon pompe l'eau à l'arrière : son charbon entre par l'avant.
            let face = if water_intake(kind).is_some() {
                -half
            } else {
                half
            };
            for i in input_ports(kind) {
                assert!((i.z - face).abs() < 0.01 && i.x.abs() < half, "{kind:?}");
            }
            if let Some(intake) = water_intake(kind) {
                assert!(
                    intake.z > half,
                    "{kind:?} : la prise d'eau dépasse à l'arrière"
                );
            }
            if let Some(o) = output_ports(kind).first()
                && kind.has_input()
            {
                assert!((o.z + half).abs() < 0.01, "{kind:?}");
            }
        }
    }

    #[test]
    fn conveyor_picks_the_free_input_nearest_to_the_aim() {
        let mut w = world();
        // Bien au-dessus du relief (150 m au plus) : seul le choix de l'entrée compte ici.
        let at = |kind, x, z| PlacedBuilding {
            kind,
            x,
            z,
            base_y: 200.0,
            foundation_bottom: 199.7,
            rotation: 0,
        };
        let mut add = |kind, x, z| {
            let id = w.sim.add_building(kind, x, z).unwrap();
            w.placed.insert(id, at(kind, x, z));
            id
        };
        let chest = add(BuildingKind::Storage, 0.0, 10.0);
        let other = add(BuildingKind::Storage, 4.0, 10.0);
        let assembler = add(BuildingKind::Assembler, 0.0, 0.0);

        // Viser le côté droit (+X) de l'arrière choisit l'entrée de droite.
        let aim = Vec3::new(0.8, 200.6, 1.5);
        let p = preview_conveyor(chest, Some(assembler), aim, &w.sim, &w.placed, &w.field).unwrap();
        assert_eq!((p.to_port, p.result), (2, Ok(())));
        assert!(p.end.abs_diff_eq(aim.with_x(0.9), 1e-5), "{}", p.end);
        w.sim
            .add_conveyor(chest, 0, assembler, p.to_port, p.start.distance(p.end))
            .unwrap();
        // Entrée de droite prise : la même visée se rabat sur sa voisine, celle du milieu.
        let p = preview_conveyor(other, Some(assembler), aim, &w.sim, &w.placed, &w.field).unwrap();
        assert_eq!((p.to_port, p.result), (1, Ok(())));
    }

    #[test]
    fn every_production_machine_has_as_many_sockets_as_slots() {
        for kind in BuildingKind::ALL {
            assert_eq!(
                module_sockets(kind).len(),
                usize::from(kind.module_slots()),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn module_preview_picks_the_nearest_free_socket() {
        let mut w = world();
        let aim = spawn_aim(&w);
        let furnace = try_place(&w, BuildingKind::Furnace, aim, FAR).building;
        let id = w
            .sim
            .add_building(BuildingKind::Furnace, furnace.x, furnace.z)
            .unwrap();
        w.placed.insert(id, furnace.clone());

        let near_second = furnace.socket_world(1).unwrap() + Vec3::Y * 0.1;
        let p = preview_module(ModuleKind::Speed, id, near_second, &w.sim, &w.placed).unwrap();
        assert_eq!((p.socket, p.result), (1, Ok(())));

        w.sim.attach_module(id, 1, ModuleKind::Speed).unwrap();
        let p = preview_module(ModuleKind::Speed, id, near_second, &w.sim, &w.placed).unwrap();
        assert_eq!(
            p.socket, 0,
            "le second est pris : on bascule sur le premier"
        );
        w.sim.attach_module(id, 0, ModuleKind::Efficiency).unwrap();
        let p = preview_module(ModuleKind::Speed, id, near_second, &w.sim, &w.placed).unwrap();
        assert_eq!(p.result, Err(ModuleError::NoSuchSocket));
    }

    #[test]
    fn ray_segment_distance() {
        let (t, gap) = ray_segment(
            Vec3::new(0.0, 1.0, -5.0),
            Vec3::Z,
            Vec3::new(-3.0, 0.8, 0.0),
            Vec3::new(3.0, 0.8, 0.0),
        );
        assert!(
            (t - 5.0).abs() < 1e-4 && (gap - 0.2).abs() < 1e-4,
            "{t} {gap}"
        );
    }

    #[test]
    fn placed_buildings_block_and_can_be_aimed_at() {
        let w = world();
        let p = try_place(&w, BuildingKind::Extractor, starter_aim(&w), FAR);
        let mut placed = PlacedBuildings::default();
        placed.insert(BuildingId(7), p.building.clone());

        let b = &p.building;
        let origin = Vec3::new(b.x - 6.0, b.base_y + 1.0, b.z);
        let (id, distance) = placed.raycast(origin, Vec3::X, 10.0).expect("visé");
        assert_eq!(id, BuildingId(7));
        assert!((distance - 4.5).abs() < 1e-3, "{distance}");
        assert_eq!(placed.obstacles().count(), 1);

        assert!(placed.remove(BuildingId(7)).is_some());
        assert_eq!(placed.raycast(origin, Vec3::X, 10.0), None);
    }

    #[test]
    fn helium_well_snaps_to_helium_pocket_and_rejects_ore_deposits() {
        let seed = WorldSeed(42);
        let field = HeightField::generate(seed, &WorldGenConfig::default());
        let rocks = RockField::generate(seed, &field, &RockConfig::default());
        let deposits = DepositField::generate_world(seed, &field, &rocks);
        let mut w = World {
            field,
            rocks,
            deposits,
            plants: Vegetation::default(),
            sim: SimWorld::default(),
            placed: PlacedBuildings::default(),
        };
        let pocket = w
            .deposits
            .all()
            .iter()
            .find(|d| d.kind == ResourceKind::Helium)
            .expect("poche de gaz hélié")
            .clone();
        let pocket_aim = Vec3::new(
            pocket.x + 0.8,
            w.field.height_at(pocket.x, pocket.z),
            pocket.z - 0.5,
        );
        // Un extracteur ne peut pas se poser sur une poche de gaz.
        assert_eq!(
            try_place(&w, BuildingKind::Extractor, pocket_aim, FAR).result,
            Err(PlacementError::NeedsHeliumWell)
        );
        // Un puits de gaz hélié refuse un gisement de minerai ou un sol vide.
        assert_eq!(
            try_place(&w, BuildingKind::HeliumWell, starter_aim(&w), FAR).result,
            Err(PlacementError::NoHeliumPocket)
        );
        assert_eq!(
            try_place(&w, BuildingKind::HeliumWell, spawn_aim(&w), FAR).result,
            Err(PlacementError::NoHeliumPocket)
        );
        // Sur la poche de gaz : aligné au centre et accepté.
        let ok = try_place(&w, BuildingKind::HeliumWell, pocket_aim, FAR);
        assert_eq!(ok.result, Ok(()));
        assert_eq!((ok.building.x, ok.building.z), (pocket.x, pocket.z));
        // Une fois occupée, un second puits est refusé.
        let id = w.sim.add_helium_well(&pocket);
        w.placed.insert(id, ok.building);
        assert_eq!(
            try_place(&w, BuildingKind::HeliumWell, pocket_aim, FAR).result,
            Err(PlacementError::DepositOccupied)
        );
    }
}
