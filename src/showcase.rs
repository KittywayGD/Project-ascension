//! Usine vitrine (`--showcase`), en Rust pur : la plus propre possible, et qui fabrique
//! les **29 objets fabricables d'origine** (ceux que le code nomme), du minerai au processeur quantique.
//!
//! - Une **plateforme** de fondations, d'un seul niveau, porte les machines alignées en
//!   colonnes : le flux va toujours dans le même sens (`u`), les répartiteurs vivent entre
//!   les colonnes. Le plan (`SLOTS`, `LINKS`) a été optimisé hors ligne pour limiter les
//!   croisements de tapis.
//! - Chaque matière entre par le bord arrière de la plateforme (`Inlet`). Le fer, le cuivre,
//!   le charbon et la pierre viennent d'extracteurs proches. L'or, le pétrole et l'uranium
//!   n'existent que dans leur biome, toujours loin : selon [`Supply`], ils arrivent par de
//!   vraies **lignes de convoyeurs** (relais au plus tous les 32 m) depuis des avant-postes,
//!   ou de **coffres** pleins posés au bord de la plateforme.
//! - Chaque extracteur a son générateur et son poteau ; la plateforme a sa rangée de
//!   générateurs et des poteaux placés là où aucun tapis ne passe.
//!
//! Tout passe par **les règles de placement du joueur** (`placement.rs`). Les rochers sous
//! la plateforme sont détruits, les plantes sous les bâtiments et les tapis sont
//! dégagées par l'appelant ([`clear_plants`]).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use bevy::math::Vec3;

use crate::building::placement::{
    FOUNDATION_CELL_M, PlacedBuildings, PlacementContext, foundation, passes_above_terrain, preview,
};
use crate::inventory::ItemKind;
use crate::simulation::energy::POLE_RANGE_M;
use crate::simulation::modules::ModuleKind;
use crate::simulation::production::CraftRecipe;
use crate::simulation::sim_world::{BuildingId, BuildingKind, Machine, SimWorld};
use crate::world::deposits::{Deposit, DepositField, ResourceKind};
use crate::world::generation::HeightField;
use crate::world::rocks::RockField;
use crate::world::vegetation::Vegetation;

/// Origine des matières qui n'existent que loin (or, pétrole, uranium).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Supply {
    /// Avant-postes sur les vrais gisements, reliés par des lignes de convoyeurs.
    #[default]
    Lines,
    /// Coffres pleins au bord de la plateforme (plusieurs heures d'autonomie).
    Chests,
}

/// Bilan de l'usine construite.
#[derive(Debug, Clone, PartialEq)]
pub struct Showcase {
    pub buildings: usize,
    pub conveyors: usize,
    /// Relais des lignes (fusionneurs à une entrée).
    pub relays: usize,
    /// Longueur cumulée des tapis hors plateforme, en mètres.
    pub line_m: f32,
    /// Centre de la plateforme, sur son dessus.
    pub center: Vec3,
    /// Point de vue d'ensemble (caméra, apparition du joueur).
    pub eye: Vec3,
    /// Emplacement de la porte des étoiles (décor), au-delà de la fin de chaîne.
    pub gate: Option<GateSite>,
}

/// Emplacement de la porte des étoiles : décor pur, absent des sauvegardes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateSite {
    /// Centre du dessus du socle.
    pub base: Vec3,
    /// Direction horizontale (unitaire) vers laquelle la porte regarde : la plateforme.
    pub forward: Vec3,
    /// Altitude du dessous du socle, sous le terrain le plus bas de l'emprise.
    pub plinth_bottom: f32,
}

/// Demi-largeur (dans le plan de la porte) et demi-profondeur du socle, en mètres.
pub const GATE_PLINTH_HALF: (f32, f32) = (8.5, 5.0);

// --- Plan de la plateforme -----------------------------------------------------------

/// Rôle d'un emplacement du plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Entrée d'une matière : relais d'une ligne, ou coffre plein (matière lointaine en
    /// mode coffres).
    Inlet(ResourceKind),
    Furnace,
    Craft(BuildingKind, CraftRecipe),
    Splitter,
    Hub,
    /// Relais (fusionneur à une entrée) qui regarde vers +`u` ou vers +`w`, posé sur
    /// `lift` dalles empilées (un pont passe au-dessus des tapis voisins).
    Relay(Facing, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Facing {
    Forward,
    Side,
}

/// Bâtiment du plan, dans le repère de l'usine : les sorties regardent vers +`u`, `w` est
/// latéral. En mètres, sur la grille de 1 m.
struct Slot {
    name: &'static str,
    role: Role,
    u: i32,
    w: i32,
}

const fn slot(name: &'static str, role: Role, u: i32, w: i32) -> Slot {
    Slot { name, role, u, w }
}

use BuildingKind::{Assembler, Crusher, Mill};
use CraftRecipe as R;
use Facing::{Forward, Side};
use ResourceKind as Res;
use Role::{Craft, Furnace, Hub, Inlet, Relay, Splitter};

// PLAN-DEBUT : dessiné à la main d'après l'optimiseur de plan, puis vérifié (aucun tapis
// ne traverse un bâtiment). Rangées de 5 m, colonnes de 8 m ; en haut la mécanique (fer,
// cuivre, moteur, circuits), en bas la chimie (acier, plastique, batteries, uranium), à
// droite la fin de chaîne. Un seul croisement, inévitable (le circuit avancé nourrit le
// cœur nucléaire, la cellule et le processeur) : il passe en pont sur deux dalles.
const SLOTS: &[Slot] = &[
    // Entrées, au bord arrière.
    slot("E_Au", Inlet(Res::Gold), -6, -5),
    slot("E_Cu", Inlet(Res::Copper), -6, 0),
    slot("E_FeA", Inlet(Res::Iron), -6, 20),
    slot("E_Stone", Inlet(Res::Stone), -6, 25),
    slot("E_U", Inlet(Res::Uranium), -6, 30),
    slot("E_FeB", Inlet(Res::Iron), -6, 35),
    slot("E_Coal", Inlet(Res::Coal), -6, 40),
    slot("E_Oil", Inlet(Res::Oil), -6, 45),
    slot("E_CuB", Inlet(Res::Copper), -6, 50),
    // Cuivre broyé → fils.
    slot("CrCu", Craft(Crusher, R::CrushCopper), 0, 0),
    slot("FuCuA", Furnace, 8, 0),
    slot("SCu", Splitter, 12, 0),
    slot("WireC", Craft(Mill, R::Wire), 16, 0),
    slot("WireM", Craft(Mill, R::Wire), 16, 5),
    // Fer broyé → engrenages, tiges, et fer des circuits.
    slot("CrFe", Craft(Crusher, R::CrushIron), 0, 20),
    slot("FuFeA", Furnace, 8, 20),
    slot("SFe", Splitter, 12, 20),
    slot("Gear", Craft(Assembler, R::Gear), 16, 15),
    slot("Rod", Craft(Mill, R::IronRod), 16, 20),
    slot("R1", Relay(Forward, 0), 24, 25),
    slot("Motor", Craft(Assembler, R::Motor), 24, 10),
    slot("H2", Hub, 32, 10),
    // Pierre.
    slot("Brick", Craft(Assembler, R::StoneBrick), 8, 25),
    slot("H1", Hub, 16, 25),
    // Or → circuits avancés.
    slot("FuAu", Furnace, 24, -5),
    slot("Circuit", Craft(Assembler, R::Circuit), 40, 10),
    slot("Adv", Craft(Assembler, R::AdvancedCircuit), 48, 10),
    slot("SA", Splitter, 56, 14),
    // Chimie et uranium.
    slot("FuU", Furnace, 8, 30),
    slot("FuFeB", Furnace, 8, 35),
    slot("Carbon", Craft(Assembler, R::Carbon), 8, 40),
    slot("SC", Splitter, 12, 40),
    slot("Steel", Craft(Assembler, R::SteelPlate), 16, 35),
    slot("Plastic", Craft(Assembler, R::Plastic), 16, 45),
    slot("FuCuB", Furnace, 16, 50),
    slot("FuelRod", Craft(Assembler, R::UraniumFuelRod), 32, 35),
    slot("Battery", Craft(Assembler, R::Battery), 32, 45),
    // Fin de chaîne.
    slot("B1", Relay(Side, 2), 57, 21),
    slot("R2", Relay(Forward, 0), 68, 6),
    slot("Nuclear", Craft(Assembler, R::NuclearCore), 64, 14),
    slot("Cell", Craft(Assembler, R::PowerCell), 64, 35),
    slot("Fusion", Craft(Assembler, R::FusionCore), 72, 25),
    slot("QP", Craft(Assembler, R::QuantumProcessor), 80, 20),
    slot("H3", Hub, 88, 20),
];

const LINKS: &[(&str, &str)] = &[
    ("E_Cu", "CrCu"),
    ("CrCu", "FuCuA"),
    ("FuCuA", "SCu"),
    ("SCu", "WireC"),
    ("SCu", "WireM"),
    ("E_FeA", "CrFe"),
    ("CrFe", "FuFeA"),
    ("FuFeA", "SFe"),
    ("SFe", "Gear"),
    ("SFe", "Rod"),
    ("SFe", "R1"),
    ("WireM", "Motor"),
    ("Gear", "Motor"),
    ("Rod", "Motor"),
    ("Motor", "H2"),
    ("E_Stone", "Brick"),
    ("Brick", "H1"),
    ("R1", "Circuit"),
    ("WireC", "Circuit"),
    ("E_Au", "FuAu"),
    ("FuAu", "Adv"),
    ("Circuit", "Adv"),
    ("Adv", "SA"),
    ("E_U", "FuU"),
    ("E_FeB", "FuFeB"),
    ("FuFeB", "Steel"),
    ("E_Coal", "Carbon"),
    ("Carbon", "SC"),
    ("SC", "Steel"),
    ("SC", "Plastic"),
    ("E_Oil", "Plastic"),
    ("FuU", "FuelRod"),
    ("Steel", "FuelRod"),
    ("Plastic", "Battery"),
    ("E_CuB", "FuCuB"),
    ("FuCuB", "Battery"),
    ("SA", "Nuclear"),
    ("SA", "B1"),
    ("SA", "R2"),
    ("R2", "QP"),
    ("B1", "Cell"),
    ("FuelRod", "Nuclear"),
    ("Battery", "Cell"),
    ("Nuclear", "Fusion"),
    ("Cell", "Fusion"),
    ("Fusion", "QP"),
    ("QP", "H3"),
];
// PLAN-FIN

/// Modules posés pour la démonstration : vitesse sur la fin de chaîne (la plus lente),
/// efficacité sur les gros consommateurs.
const MODULES: &[(&str, ModuleKind, ModuleKind)] = &[
    ("QP", ModuleKind::Speed, ModuleKind::Speed),
    ("Fusion", ModuleKind::Speed, ModuleKind::Speed),
    ("Cell", ModuleKind::Speed, ModuleKind::Efficiency),
    ("Nuclear", ModuleKind::Speed, ModuleKind::Efficiency),
    ("CrFe", ModuleKind::Efficiency, ModuleKind::Efficiency),
    ("CrCu", ModuleKind::Efficiency, ModuleKind::Efficiency),
];

/// Centrale de la plateforme : générateurs en bloc dans le coin libre, en bas à droite
/// (colonnes tous les 4 m, rangées tous les 5 m).
const POWER_BLOCK: (i32, i32) = (74, 36);
const POWER_COLUMNS: i32 = 4;
/// Portée des poteaux retenue (un peu sous la vraie, pour les arrondis).
const POLE_REACH_M: f32 = POLE_RANGE_M - 0.4;
/// Relais d'une ligne : au plus tous les `RELAY_STEP_M` (un tapis fait 40 m au plus).
const RELAY_STEP_M: f32 = 32.0;
/// Coffre plein : 18 cases de 100.
const CHEST_FILL: u32 = 1800;
/// Case de la grille de recherche des lignes.
const CELL_M: f32 = 4.0;

// --- Repère de l'usine ---------------------------------------------------------------

/// Position et orientation de la plateforme dans le monde. Les axes restent alignés sur
/// la grille mondiale : un quart de tour, et éventuellement un miroir (tous les ports
/// sont symétriques autour de l'axe du flux).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Frame {
    ox: i32,
    oz: i32,
    quarter: u8,
    mirror: bool,
}

impl Frame {
    /// Directions monde (x, z) de `u` (flux) et de `w` (latéral).
    fn axes(self) -> ((i32, i32), (i32, i32)) {
        let du = match self.quarter % 4 {
            0 => (1, 0),
            1 => (0, -1),
            2 => (-1, 0),
            _ => (0, 1),
        };
        let dw = (-du.1, du.0);
        let dw = if self.mirror { (-dw.0, -dw.1) } else { dw };
        (du, dw)
    }

    fn world(self, u: i32, w: i32) -> (f32, f32) {
        let ((ux, uz), (wx, wz)) = self.axes();
        (
            (self.ox + u * ux + w * wx) as f32,
            (self.oz + u * uz + w * wz) as f32,
        )
    }

    /// Rotation des bâtiments dont la sortie regarde vers +`u`.
    fn rotation(self) -> u8 {
        rotation_facing(self.axes().0)
    }
}

/// Rotation (quarts de tour) d'un bâtiment dont l'avant regarde vers `dir` (x, z).
fn rotation_facing(dir: (i32, i32)) -> u8 {
    match dir {
        (0, -1) => 0,
        (-1, 0) => 1,
        (0, 1) => 2,
        _ => 3,
    }
}

/// Rectangle local [u0, u1] × [w0, w1] couvert par la plateforme, aligné sur les dalles.
#[derive(Debug, Clone, Copy)]
struct Rect {
    u0: i32,
    u1: i32,
    w0: i32,
    w1: i32,
}

impl Rect {
    fn cells(self) -> impl Iterator<Item = (i32, i32)> {
        let step = FOUNDATION_CELL_M as i32;
        (self.u0..self.u1)
            .step_by(step as usize)
            .flat_map(move |u| {
                (self.w0..self.w1)
                    .step_by(step as usize)
                    .map(move |w| (u + step / 2, w + step / 2))
            })
    }
}

/// Bâtiments de la plateforme : le plan, puis la rangée de générateurs.
struct Plan {
    slots: Vec<(String, Role, i32, i32)>,
    generators: Vec<(i32, i32)>,
    rect: Rect,
}

fn plan(generators: usize) -> Plan {
    let slots: Vec<_> = SLOTS
        .iter()
        .map(|s| (s.name.to_string(), s.role, s.u, s.w))
        .collect();
    let generators: Vec<_> = (0..generators as i32)
        .map(|i| {
            (
                POWER_BLOCK.0 + (i % POWER_COLUMNS) * 4,
                POWER_BLOCK.1 + (i / POWER_COLUMNS) * 5,
            )
        })
        .collect();
    let half = |role: Role| match role {
        Inlet(_) | Splitter | Relay(..) => 1,
        _ => 2,
    };
    let us = slots
        .iter()
        .map(|(_, r, u, _)| (u - half(*r), u + half(*r)))
        .chain(generators.iter().map(|&(u, _)| (u - 2, u + 2)));
    let ws = slots
        .iter()
        .map(|(_, r, _, w)| (w - half(*r), w + half(*r)))
        .chain(generators.iter().map(|&(_, w)| (w - 2, w + 2)));
    let step = FOUNDATION_CELL_M as i32;
    let (lo_u, hi_u) = us.fold((i32::MAX, i32::MIN), |(a, b), (lo, hi)| {
        (a.min(lo), b.max(hi))
    });
    let (lo_w, hi_w) = ws.fold((i32::MAX, i32::MIN), |(a, b), (lo, hi)| {
        (a.min(lo), b.max(hi))
    });
    let rect = Rect {
        u0: lo_u.div_euclid(step) * step,
        u1: (hi_u + step - 1).div_euclid(step) * step,
        w0: lo_w.div_euclid(step) * step,
        w1: (hi_w + step - 1).div_euclid(step) * step,
    };
    Plan {
        slots,
        generators,
        rect,
    }
}

/// Puissance demandée à plein régime par les machines de la plateforme, en watts.
fn platform_demand_w() -> u64 {
    SLOTS
        .iter()
        .map(|s| match s.role {
            Furnace => 50_000,
            Craft(kind, _) => kind.crafter().map_or(0, |c| c.power_w()),
            _ => 0,
        })
        .sum()
}

// --- Choix du site -------------------------------------------------------------------

/// Relief d'une case de dalle : dessus d'une dalle posée au sol, et point le plus bas.
#[derive(Debug, Clone, Copy)]
struct CellGround {
    top: f32,
    low: f32,
    /// Gisement ou eau : pas de dalle.
    forbidden: bool,
}

/// Dessus d'une dalle posée sur le terrain (comme `placement::ground_slab_top`).
fn slab_top(field: &HeightField, x: f32, z: f32) -> (f32, f32) {
    let half = FOUNDATION_CELL_M / 2.0;
    let (plateau, bottom, _) = foundation(field, x, z, half);
    let top = (plateau / 0.5).ceil() * 0.5;
    (top.max(0.5), bottom + 0.3)
}

fn cell_ground(field: &HeightField, deposits: &DepositField, x: f32, z: f32) -> CellGround {
    let half = FOUNDATION_CELL_M / 2.0;
    let (top, low) = slab_top(field, x, z);
    let deposit = deposits.near(x, z, half * 1.5).any(|d| {
        let dx = (d.x - x).abs() - half;
        let dz = (d.z - z).abs() - half;
        dx.max(0.0).hypot(dz.max(0.0)) < d.radius
    });
    CellGround {
        top,
        low,
        forbidden: deposit || low < 0.8,
    }
}

/// Meilleur site près de `home` : plateforme d'un seul niveau, piliers les plus courts
/// possible (8 m au plus), ni gisement ni eau dessous, pas trop loin.
fn find_site(
    field: &HeightField,
    deposits: &DepositField,
    rect: Rect,
    home: (f32, f32),
) -> Option<(Frame, f32)> {
    // Entrées des matières proches : leurs gisements doivent être à deux pas.
    let near_inlets: Vec<(ResourceKind, i32, i32)> = SLOTS
        .iter()
        .filter_map(|s| match s.role {
            Inlet(resource) if !is_far(resource) => Some((resource, s.u, s.w)),
            _ => None,
        })
        .collect();
    let nearest = |resource: ResourceKind, x: f32, z: f32| {
        [60.0, 160.0]
            .into_iter()
            .find_map(|reach| {
                deposits
                    .near(x, z, reach)
                    .filter(|d| d.kind == resource)
                    .map(|d| dist((d.x, d.z), (x, z)))
                    .min_by(f32::total_cmp)
            })
            .unwrap_or(300.0)
    };
    const SEARCH_M: i32 = 220;
    const MAX_PIER_M: f32 = 7.5;
    let step = FOUNDATION_CELL_M as i32;
    let hx = (home.0 as i32).div_euclid(step) * step;
    let hz = (home.1 as i32).div_euclid(step) * step;
    let mut grounds: HashMap<(i32, i32), CellGround> = HashMap::new();
    let mut ground = |x: i32, z: i32| {
        *grounds
            .entry((x, z))
            .or_insert_with(|| cell_ground(field, deposits, x as f32, z as f32))
    };
    let cells: Vec<(i32, i32)> = rect.cells().collect();
    let mut best: Option<(f32, Frame, f32)> = None;
    for quarter in 0..4 {
        for mirror in [false, true] {
            for dz in (-SEARCH_M..=SEARCH_M).step_by(step as usize) {
                for dx in (-SEARCH_M..=SEARCH_M).step_by(step as usize) {
                    let frame = Frame {
                        ox: hx + dx,
                        oz: hz + dz,
                        quarter,
                        mirror,
                    };
                    let (mut top, mut low, mut sum_low) = (f32::MIN, f32::MAX, 0.0);
                    let mut ok = true;
                    for &(u, w) in &cells {
                        let (x, z) = frame.world(u, w);
                        let g = ground(x as i32, z as i32);
                        if g.forbidden {
                            ok = false;
                            break;
                        }
                        top = top.max(g.top);
                        low = low.min(g.low);
                        sum_low += g.low;
                        if top - low > MAX_PIER_M {
                            ok = false;
                            break;
                        }
                    }
                    if !ok {
                        continue;
                    }
                    let mean_pier = top - sum_low / cells.len() as f32;
                    let (cx, cz) = frame.world((rect.u0 + rect.u1) / 2, (rect.w0 + rect.w1) / 2);
                    let away = (cx - home.0).hypot(cz - home.1);
                    let mut score = mean_pier + away / 40.0;
                    if best.is_some_and(|(s, _, _)| score >= s) {
                        continue;
                    }
                    // Lignes locales : distance de chaque entrée à son gisement.
                    score += near_inlets
                        .iter()
                        .map(|&(resource, u, w)| {
                            let (x, z) = frame.world(u - 20, w);
                            nearest(resource, x, z)
                        })
                        .sum::<f32>()
                        / 25.0;
                    if best.is_none_or(|(s, _, _)| score < s) {
                        best = Some((score, frame, top));
                    }
                }
            }
        }
    }
    best.map(|(_, frame, level)| (frame, level))
}

// --- Construction --------------------------------------------------------------------

/// Tout ce qu'il faut pour poser des bâtiments selon les règles du joueur.
struct Builder<'a> {
    field: &'a HeightField,
    deposits: &'a DepositField,
    rocks: &'a RockField,
    sim: &'a mut SimWorld,
    placed: &'a mut PlacedBuildings,
}

impl Builder<'_> {
    /// Pose `kind` visé en `aim` (au sol, ou sur le dessus d'une dalle).
    fn place(&mut self, kind: BuildingKind, aim: Vec3, rotation: u8) -> Option<BuildingId> {
        let no_plants = Vegetation::default();
        let ctx = PlacementContext {
            field: self.field,
            deposits: self.deposits,
            rocks: self.rocks,
            plants: &no_plants,
            sim: self.sim,
            placed: self.placed,
            // Le joueur apparaît au point de vue, à l'écart.
            player: (Vec3::splat(f32::MAX), 0.0),
        };
        let p = preview(kind, aim, rotation, &ctx);
        p.result.ok()?;
        let id = match kind {
            BuildingKind::Extractor => self.sim.add_extractor(self.deposits.get(p.deposit?)?),
            _ => self.sim.add_building(kind, p.building.x, p.building.z)?,
        };
        self.placed.insert(id, p.building);
        Some(id)
    }

    /// Pose au sol en (x, z), en décalant au besoin le long de `slide` (jusqu'à 6 m).
    fn place_near(
        &mut self,
        kind: BuildingKind,
        (x, z): (f32, f32),
        rotation: u8,
        slide: (f32, f32),
    ) -> Option<BuildingId> {
        [0.0, -1.0, 1.0, -2.0, 2.0, -3.0, 3.0, -4.0, 4.0, -6.0, 6.0]
            .into_iter()
            .find_map(|k| {
                let (px, pz) = (x + slide.0 * k, z + slide.1 * k);
                let aim = Vec3::new(px, self.field.height_at(px, pz), pz);
                self.place(kind, aim, rotation)
            })
    }

    fn remove(&mut self, id: BuildingId) {
        self.sim.remove(id);
        self.placed.remove(id);
    }

    /// Relie `from` à `to`. Un répartiteur sert sa cible par la sortie de son côté (devant
    /// si elle est dans l'axe) ; la cible reçoit par l'entrée libre la plus proche.
    fn connect(&mut self, from: BuildingId, to: BuildingId) -> Result<f32, ConnectError> {
        let source = self.placed.get(from).ok_or(ConnectError::Missing)?;
        let target = self.placed.get(to).ok_or(ConnectError::Missing)?;
        let free_outputs: Vec<u8> = (0..source.kind.output_ports())
            .filter(|&port| self.sim.output_port_free(from, port))
            .collect();
        let from_port = if source.kind == BuildingKind::Splitter {
            // Écart latéral de la cible, le long de l'axe gauche-droite du répartiteur.
            let (left, right) = (
                source.output_world(1).ok_or(ConnectError::Missing)?,
                source.output_world(2).ok_or(ConnectError::Missing)?,
            );
            let axis = Vec3::new(right.x - left.x, 0.0, right.z - left.z).normalize();
            let offset = Vec3::new(target.x - source.x, 0.0, target.z - source.z).dot(axis);
            let wanted = if offset.abs() < 1.5 {
                0
            } else if offset < 0.0 {
                1
            } else {
                2
            };
            free_outputs
                .contains(&wanted)
                .then_some(wanted)
                .ok_or(ConnectError::Rule)?
        } else {
            let center = Vec3::new(target.x, target.base_y, target.z);
            *free_outputs
                .iter()
                .min_by(|a, b| {
                    let d = |p: u8| {
                        source
                            .output_world(p)
                            .map_or(f32::MAX, |q| q.distance(center))
                    };
                    d(**a).total_cmp(&d(**b))
                })
                .ok_or(ConnectError::Rule)?
        };
        let start = source
            .output_world(from_port)
            .ok_or(ConnectError::Missing)?;
        let to_port = (0..target.kind.input_ports())
            .filter(|&port| self.sim.input_free(to, port))
            .min_by(|a, b| {
                let d = |p: u8| {
                    target
                        .input_world(p)
                        .map_or(f32::MAX, |q| q.distance(start))
                };
                d(*a).total_cmp(&d(*b))
            })
            .ok_or(ConnectError::Rule)?;
        let end = target.input_world(to_port).ok_or(ConnectError::Missing)?;
        let length = start.distance(end);
        self.sim
            .check_conveyor(from, from_port, to, to_port, length)
            .map_err(|_| ConnectError::Rule)?;
        if !passes_above_terrain(start, end, self.field) {
            return Err(ConnectError::Terrain);
        }
        self.sim
            .add_conveyor(from, from_port, to, to_port, length)
            .map_err(|_| ConnectError::Rule)?;
        Ok(length)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConnectError {
    Missing,
    Terrain,
    Rule,
}

/// Construit l'usine dans `sim` et `placed`, près du point d'apparition. En cas d'échec,
/// rien n'est modifié (les rochers détruits non plus).
pub fn build_showcase(
    field: &HeightField,
    deposits: &DepositField,
    rocks: &mut RockField,
    sim: &mut SimWorld,
    placed: &mut PlacedBuildings,
    supply: Supply,
) -> Result<Showcase, String> {
    let home = field.find_spawn().ok_or("pas de terre émergée")?;
    let generators =
        platform_demand_w().div_ceil(crate::simulation::energy::GENERATOR_POWER_W) as usize + 1;
    let plan = plan(generators);
    let (frame, level) =
        find_site(field, deposits, plan.rect, home).ok_or("aucun site assez plat")?;

    let mut trial_rocks = rocks.clone();
    let mut trial_sim = sim.clone();
    let mut trial_placed = placed.clone();
    let showcase = build_at(
        field,
        deposits,
        &mut trial_rocks,
        &mut trial_sim,
        &mut trial_placed,
        &plan,
        frame,
        level,
        supply,
    )?;
    *rocks = trial_rocks;
    *sim = trial_sim;
    *placed = trial_placed;
    Ok(showcase)
}

/// Détruit les rochers qui touchent le rectangle monde donné (bornes x puis z).
fn destroy_rocks_in(rocks: &mut RockField, (min_x, max_x): (f32, f32), (min_z, max_z): (f32, f32)) {
    let doomed: Vec<_> = rocks
        .near(
            (min_x + max_x) / 2.0,
            (min_z + max_z) / 2.0,
            (max_x - min_x).max(max_z - min_z),
        )
        .filter(|r| {
            let dx = (r.x - r.x.clamp(min_x, max_x)).abs();
            let dz = (r.z - r.z.clamp(min_z, max_z)).abs();
            dx.hypot(dz) < r.radius
        })
        .map(|r| r.id)
        .collect();
    for id in doomed {
        rocks.destroy(id);
    }
}

/// Cherche, au-delà de la fin de chaîne (+`u`), le terrain le plus plat où poser la porte
/// des étoiles, face à la plateforme. Le socle masque ce qui reste de pente.
fn find_gate_site(field: &HeightField, frame: Frame, rect: Rect, level: f32) -> Option<GateSite> {
    const MIN_LAND_M: f32 = 2.5;
    const MAX_RANGE_M: f32 = 2.5;
    let ((ux, uz), (wx, wz)) = frame.axes();
    let forward = Vec3::new(-ux as f32, 0.0, -uz as f32);
    let (hw, hd) = GATE_PLINTH_HALF;
    let w_mid = (rect.w0 + rect.w1) / 2;
    let mut best: Option<(f32, GateSite)> = None;
    for du in (26..=80).step_by(4) {
        for dw in (-28..=28).step_by(4) {
            let (cx, cz) = frame.world(rect.u1 + du, w_mid + dw);
            let (mut low, mut high) = (f32::MAX, f32::MIN);
            for i in -4..=4 {
                for j in -2..=2 {
                    // i le long du plan de la porte (w), j en profondeur (u).
                    let (a, b) = (i as f32 * hw / 4.0, j as f32 * hd / 2.0);
                    let x = cx + a * wx as f32 + b * ux as f32;
                    let z = cz + a * wz as f32 + b * uz as f32;
                    let h = field.height_at(x, z);
                    low = low.min(h);
                    high = high.max(h);
                }
            }
            let range = high - low;
            if low < MIN_LAND_M || range > MAX_RANGE_M {
                continue;
            }
            // Plat d'abord, puis près de l'axe du flux et pas trop loin.
            let score = range * 10.0 + dw.abs() as f32 * 0.1 + du as f32 * 0.05;
            if best.is_none_or(|(s, _)| score < s) {
                best = Some((
                    score,
                    GateSite {
                        base: Vec3::new(cx, high.max(level) + 0.4, cz),
                        forward,
                        plinth_bottom: low - 1.5,
                    },
                ));
            }
        }
    }
    best.map(|(_, site)| site)
}

#[allow(clippy::too_many_arguments)]
fn build_at(
    field: &HeightField,
    deposits: &DepositField,
    rocks: &mut RockField,
    sim: &mut SimWorld,
    placed: &mut PlacedBuildings,
    plan: &Plan,
    frame: Frame,
    level: f32,
    supply: Supply,
) -> Result<Showcase, String> {
    // Rochers sous la plateforme (et sa marge d'un mètre) : détruits.
    let corners = [
        frame.world(plan.rect.u0 - 1, plan.rect.w0 - 1),
        frame.world(plan.rect.u1 + 1, plan.rect.w1 + 1),
    ];
    let (min_x, max_x) = (
        corners[0].0.min(corners[1].0),
        corners[0].0.max(corners[1].0),
    );
    let (min_z, max_z) = (
        corners[0].1.min(corners[1].1),
        corners[0].1.max(corners[1].1),
    );
    destroy_rocks_in(rocks, (min_x, max_x), (min_z, max_z));

    let mut b = Builder {
        field,
        deposits,
        rocks,
        sim,
        placed,
    };
    let rotation = frame.rotation();

    // 1. Dalles : la plus haute d'abord, au sol, puis de proche en proche au même niveau.
    let cells: Vec<(i32, i32)> = plan.rect.cells().collect();
    let highest = cells
        .iter()
        .copied()
        .find(|&(u, w)| {
            let (x, z) = frame.world(u, w);
            (slab_top(field, x, z).0 - level).abs() < 0.01
        })
        .ok_or("dalle la plus haute introuvable")?;
    let (x, z) = frame.world(highest.0, highest.1);
    let first = b
        .place(
            BuildingKind::Foundation,
            Vec3::new(x, field.height_at(x, z), z),
            0,
        )
        .ok_or("première dalle refusée")?;
    let mut slabs: HashMap<(i32, i32), BuildingId> = HashMap::from([(highest, first)]);
    let mut queue = vec![highest];
    let wanted: HashSet<(i32, i32)> = cells.iter().copied().collect();
    let step = FOUNDATION_CELL_M as i32;
    while let Some((u, w)) = queue.pop() {
        let slab = b
            .placed
            .get(slabs[&(u, w)])
            .cloned()
            .ok_or("dalle perdue")?;
        for (du, dw) in [(step, 0), (-step, 0), (0, step), (0, -step)] {
            let next = (u + du, w + dw);
            if !wanted.contains(&next) || slabs.contains_key(&next) {
                continue;
            }
            // Viser le côté de la dalle posée, vers la case voisine.
            let (nx, nz) = frame.world(next.0, next.1);
            let dir = Vec3::new(nx - slab.x, 0.0, nz - slab.z).normalize() * 1.9;
            let aim = Vec3::new(slab.x, slab.base_y - 0.5, slab.z) + dir;
            let id = b
                .place(BuildingKind::Foundation, aim, 0)
                .ok_or(format!("dalle refusée en ({nx}, {nz})"))?;
            slabs.insert(next, id);
            queue.push(next);
        }
    }

    // 2. Machines du plan, posées à plat sur les dalles.
    let mut ids: HashMap<String, BuildingId> = HashMap::new();
    let (_, side_axis) = frame.axes();
    for (name, role, u, w) in &plan.slots {
        let kind = match *role {
            Inlet(resource) if supply == Supply::Chests && is_far(resource) => {
                BuildingKind::Storage
            }
            Inlet(_) | Relay(..) => BuildingKind::Merger,
            Furnace => BuildingKind::Furnace,
            Craft(kind, _) => kind,
            Splitter => BuildingKind::Splitter,
            Hub => BuildingKind::Hub,
        };
        let (x, z) = frame.world(*u, *w);
        let (facing, lift) = match *role {
            Relay(Side, lift) => (rotation_facing(side_axis), lift),
            Relay(Forward, lift) => (rotation, lift),
            _ => (rotation, 0),
        };
        // Pont : dalles empilées sur celle de la plateforme, visées par le dessus.
        let mut top = level;
        for _ in 0..lift {
            b.place(BuildingKind::Foundation, Vec3::new(x, top, z), 0)
                .ok_or(format!("{name} : dalle empilée refusée"))?;
            top += crate::building::placement::FOUNDATION_STACK_M;
        }
        let id = b
            .place(kind, Vec3::new(x, top, z), facing)
            .ok_or(format!("{name} refusé sur la plateforme"))?;
        match (
            role,
            &mut b.sim.building_mut(id).ok_or("bâtiment perdu")?.machine,
        ) {
            (Craft(_, recipe), Machine::Crafter(c)) => {
                if !c.set_recipe(*recipe) {
                    return Err(format!("{name} : recette refusée"));
                }
            }
            (Inlet(resource), Machine::Storage(chest)) => {
                if let Some(ore) = ItemKind::ore_of(*resource) {
                    chest.add(ore, CHEST_FILL);
                }
            }
            _ => {}
        }
        ids.insert(name.clone(), id);
    }

    // 3. Tapis de la plateforme. Les liaisons les plus obliques d'abord : chacune prend
    // l'entrée de son côté, et les tapis ne se croisent pas devant les machines.
    let lateral: HashMap<&str, i32> = SLOTS.iter().map(|s| (s.name, s.w)).collect();
    let mut links: Vec<&(&str, &str)> = LINKS.iter().collect();
    links.sort_by_key(|(from, to)| Reverse((lateral[from] - lateral[to]).abs()));
    let mut conveyors = 0;
    for (from, to) in links {
        b.connect(ids[*from], ids[*to])
            .map_err(|e| format!("tapis {from} → {to} : {e:?}"))?;
        conveyors += 1;
    }

    // 4. Générateurs, puis poteaux là où aucun tapis ne passe.
    let mut powered: Vec<BuildingId> = Vec::new();
    for &(u, w) in &plan.generators {
        let (x, z) = frame.world(u, w);
        let id = b
            .place(BuildingKind::Generator, Vec3::new(x, level, z), rotation)
            .ok_or("générateur refusé")?;
        powered.push(id);
    }
    powered.extend(ids.values().copied().filter(|id| {
        b.sim
            .building(*id)
            .is_some_and(|x| x.machine.kind().is_power_node())
    }));
    place_poles(&mut b, frame, plan.rect, level, &powered)?;

    // 5. Modules.
    for (name, first, second) in MODULES {
        let host = ids[*name];
        for (socket, kind) in [(0, *first), (1, *second)] {
            b.sim
                .attach_module(host, socket, kind)
                .map_err(|e| format!("module sur {name} : {e:?}"))?;
        }
    }

    // 6. Approvisionnement : extracteurs et lignes jusqu'aux entrées.
    let mut router = LineRouter::new(field, deposits, frame, plan.rect);
    let mut relays = 0;
    let mut line_m = 0.0;
    let mut inlets: Vec<_> = plan
        .slots
        .iter()
        .filter_map(|(name, role, _, w)| match role {
            Inlet(resource) => Some((name.clone(), *resource, *w)),
            _ => None,
        })
        .collect();
    // Les lignes lointaines d'abord (un seul gisement possible), puis les proches, qui
    // choisissent parmi plusieurs gisements.
    inlets.sort_by_key(|(_, resource, w)| (!is_far(*resource), *w));
    for (name, resource, _) in inlets {
        if supply == Supply::Chests && is_far(resource) {
            continue;
        }
        let inlet = ids[&name];
        let line = supply_line(&mut b, &mut router, resource, inlet)
            .ok_or(format!("pas de ligne pour {name}"))?;
        relays += line.relays;
        line_m += line.length_m;
        conveyors += line.conveyors;
    }

    let (cx, cz) = frame.world(
        (plan.rect.u0 + plan.rect.u1) / 2,
        (plan.rect.w0 + plan.rect.w1) / 2,
    );
    let center = Vec3::new(cx, level, cz);
    // Vue d'ensemble : en retrait du coin de sortie, en hauteur.
    let (ex, ez) = frame.world(plan.rect.u1 + 22, plan.rect.w1 + 28);
    let eye = Vec3::new(ex, field.height_at(ex, ez).max(level) + 30.0, ez);
    let buildings = b.sim.buildings().count();
    let gate = find_gate_site(field, frame, plan.rect, level);
    if let Some(site) = gate {
        // Les rochers sous le socle sont détruits (les plantes, par l'appelant).
        let (hw, hd) = GATE_PLINTH_HALF;
        let reach = hw.max(hd) + 1.0;
        destroy_rocks_in(
            rocks,
            (site.base.x - reach, site.base.x + reach),
            (site.base.z - reach, site.base.z + reach),
        );
    }
    Ok(Showcase {
        buildings,
        conveyors,
        relays,
        line_m,
        center,
        eye,
        gate,
    })
}

/// Matière qui n'existe que dans un biome lointain.
fn is_far(resource: ResourceKind) -> bool {
    resource.exclusive_biome().is_some()
}

// --- Poteaux -------------------------------------------------------------------------

/// Pose des poteaux sur la plateforme pour relier `powered` en un seul réseau : glouton
/// (chaque poteau couvre le plus de machines possible), puis ponts entre les réseaux.
/// Les emplacements où passe un tapis, ou trop près d'un bâtiment, sont exclus.
fn place_poles(
    b: &mut Builder,
    frame: Frame,
    rect: Rect,
    level: f32,
    powered: &[BuildingId],
) -> Result<(), String> {
    let segments: Vec<(Vec3, Vec3)> = b
        .sim
        .conveyors()
        .filter_map(|(_, c)| b.placed.conveyor_ends(c.from, c.from_port, c.to, c.to_port))
        .collect();
    // Bâtiments posés sur la plateforme, et dalles empilées (ponts).
    let footprints: Vec<(f32, f32, f32)> = b
        .placed
        .iter()
        .filter(|(_, p)| p.kind != BuildingKind::Foundation || p.base_y > level + 0.5)
        .map(|(_, p)| (p.x, p.z, p.dims().half))
        .collect();
    let targets: Vec<(f32, f32)> = powered
        .iter()
        .filter_map(|id| b.placed.get(*id).map(|p| (p.x, p.z)))
        .collect();
    // Emplacements libres : loin des bâtiments et des tapis. D'abord un quadrillage
    // régulier (tous les 4 m le long du flux, entre deux rangées), sinon partout.
    let free = |x: f32, z: f32| {
        footprints
            .iter()
            .all(|&(bx, bz, h)| (x - bx).abs() > h + 0.4 || (z - bz).abs() > h + 0.4)
            && segments
                .iter()
                .all(|(a, c)| segment_distance((x, z), (a.x, a.z), (c.x, c.z)) > 1.0)
    };
    let spots = |lattice: bool| -> Vec<(f32, f32)> {
        (rect.u0 + 1..rect.u1)
            .flat_map(|u| (rect.w0 + 1..rect.w1).map(move |w| (u, w)))
            .filter(|&(u, w)| !lattice || (u.rem_euclid(4) == 0 && w.rem_euclid(5) == 3))
            .map(|(u, w)| frame.world(u, w))
            .filter(|&(x, z)| free(x, z))
            .collect()
    };
    let poles = cover_with_poles(&spots(true), &targets)
        .or_else(|| cover_with_poles(&spots(false), &targets))
        .ok_or("impossible d'alimenter toutes les machines")?;
    for (x, z) in poles {
        b.place(BuildingKind::Pole, Vec3::new(x, level, z), frame.rotation())
            .ok_or(format!("poteau refusé en ({x}, {z})"))?;
    }
    Ok(())
}

/// Poteaux choisis parmi `candidates` : chaque cible à portée d'un poteau (glouton), puis
/// tous les poteaux reliés en un seul réseau. `None` si c'est impossible.
fn cover_with_poles(candidates: &[(f32, f32)], targets: &[(f32, f32)]) -> Option<Vec<(f32, f32)>> {
    let within = |a: (f32, f32), c: (f32, f32)| (a.0 - c.0).hypot(a.1 - c.1) <= POLE_REACH_M;
    let mut poles: Vec<(f32, f32)> = Vec::new();
    let mut covered = vec![false; targets.len()];
    // Couverture : chaque machine à portée d'un poteau.
    while covered.iter().any(|c| !c) {
        let best = candidates
            .iter()
            .copied()
            .map(|c| {
                let gain = targets
                    .iter()
                    .zip(&covered)
                    .filter(|(t, done)| !**done && within(**t, c))
                    .count();
                let linked = poles.is_empty() || poles.iter().any(|p| within(*p, c));
                (gain, linked, c)
            })
            .filter(|(gain, _, _)| *gain > 0)
            .max_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)))?;
        poles.push(best.2);
        for (t, done) in targets.iter().zip(covered.iter_mut()) {
            *done |= within(*t, best.2);
        }
    }
    // Connexité : relier les groupes de poteaux, au plus court.
    for _ in 0..200 {
        let groups = pole_groups(&poles);
        if groups.iter().all(|&g| g == 0) {
            break;
        }
        let (a, c) = poles
            .iter()
            .enumerate()
            .filter(|(i, _)| groups[*i] == 0)
            .flat_map(|(_, a)| {
                poles
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| groups[*j] != 0)
                    .map(move |(_, c)| (*a, *c))
            })
            .min_by(|x, y| dist(x.0, x.1).total_cmp(&dist(y.0, y.1)))?;
        let bridge = candidates
            .iter()
            .copied()
            .filter(|p| within(*p, a) && !poles.contains(p))
            .min_by(|x, y| dist(*x, c).total_cmp(&dist(*y, c)))?;
        poles.push(bridge);
    }
    pole_groups(&poles).iter().all(|&g| g == 0).then_some(poles)
}

/// Groupe (composante connexe) de chaque poteau ; le premier est le groupe 0.
fn pole_groups(poles: &[(f32, f32)]) -> Vec<usize> {
    let mut group = vec![usize::MAX; poles.len()];
    let mut next = 0;
    for start in 0..poles.len() {
        if group[start] != usize::MAX {
            continue;
        }
        let mut stack = vec![start];
        group[start] = next;
        while let Some(i) = stack.pop() {
            for j in 0..poles.len() {
                if group[j] == usize::MAX && dist(poles[i], poles[j]) <= POLE_REACH_M {
                    group[j] = next;
                    stack.push(j);
                }
            }
        }
        next += 1;
    }
    group
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Distance du point `p` au segment [a, b], dans le plan.
fn segment_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (abx, abz) = (b.0 - a.0, b.1 - a.1);
    let len_sq = abx * abx + abz * abz;
    let t = if len_sq < 1e-6 {
        0.0
    } else {
        (((p.0 - a.0) * abx + (p.1 - a.1) * abz) / len_sq).clamp(0.0, 1.0)
    };
    dist(p, (a.0 + abx * t, a.1 + abz * t))
}

// --- Lignes d'approvisionnement ------------------------------------------------------

/// Direction d'une ligne sur la grille : +X, -Z, -X, +Z.
const DIRS: [(i32, i32); 4] = [(1, 0), (0, -1), (-1, 0), (0, 1)];

/// Recherche des lignes sur une grille de 4 m : évite l'eau, les pentes raides, les
/// gisements et la plateforme ; préfère les lignes droites et ne longe jamais une ligne
/// déjà posée (la croiser coûte cher).
struct LineRouter<'a> {
    field: &'a HeightField,
    deposits: &'a DepositField,
    /// Plateforme et sa marge, en cases.
    platform: (i32, i32, i32, i32),
    /// Cases déjà prises par une ligne, avec leur axe (0 = X, 1 = Z).
    used: HashMap<(i32, i32), u8>,
    /// Coût de traversée de chaque case (`None` : interdite), calculé à la demande.
    terrain: HashMap<(i32, i32), Option<u32>>,
}

impl<'a> LineRouter<'a> {
    fn new(field: &'a HeightField, deposits: &'a DepositField, frame: Frame, rect: Rect) -> Self {
        let a = frame.world(rect.u0 - 6, rect.w0 - 6);
        let c = frame.world(rect.u1 + 6, rect.w1 + 6);
        let platform = (
            cell_of(a.0.min(c.0)),
            cell_of(a.0.max(c.0)),
            cell_of(a.1.min(c.1)),
            cell_of(a.1.max(c.1)),
        );
        Self {
            field,
            deposits,
            platform,
            used: HashMap::new(),
            terrain: HashMap::new(),
        }
    }

    /// Surcoût d'une case selon sa pente ; `None` si on ne peut pas y passer (eau,
    /// gisement, plateforme, falaise où aucun relais ne tient).
    fn terrain_cost(&mut self, cell: (i32, i32)) -> Option<u32> {
        let (field, deposits, platform) = (self.field, self.deposits, self.platform);
        *self.terrain.entry(cell).or_insert_with(|| {
            let (x, z) = cell_center(cell);
            let (p0x, p1x, p0z, p1z) = platform;
            let on_platform = (p0x..=p1x).contains(&cell.0) && (p0z..=p1z).contains(&cell.1);
            let half = CELL_M / 2.0;
            let heights = [(-half, -half), (half, -half), (-half, half), (half, half)]
                .map(|(dx, dz)| field.height_at(x + dx, z + dz));
            let (lo, hi) = heights
                .iter()
                .fold((f32::MAX, f32::MIN), |(lo, hi), h| (lo.min(*h), hi.max(*h)));
            let deposit = deposits
                .near(x, z, CELL_M)
                .any(|d| dist((x, z), (d.x, d.z)) < d.radius + 1.5);
            // Un relais (2 m) tient tant que la pente reste sous ~120 %.
            let blocked = on_platform || lo < 0.8 || hi - lo > 4.8 || deposit;
            (!blocked).then_some(((hi - lo) * 4.0) as u32)
        })
    }

    /// Chemin de cases de `start` jusqu'à `goal`, en y arrivant dans la direction
    /// `goal_dir`. Le départ (sur un gisement) est toujours permis.
    fn route(
        &mut self,
        source: &Deposit,
        goal: (i32, i32),
        goal_dir: usize,
    ) -> Option<(Vec<((i32, i32), usize)>, u32)> {
        let start = (cell_of(source.x), cell_of(source.z));
        // Autour du gisement de départ, seule la pente compte : la ligne doit en sortir.
        let field = self.field;
        let own = |c: (i32, i32)| dist(cell_center(c), (source.x, source.z)) < source.radius + 6.0;
        let near_source_cost = |c: (i32, i32)| {
            let (x, z) = cell_center(c);
            let h = CELL_M / 2.0;
            let heights = [(-h, -h), (h, -h), (-h, h), (h, h)]
                .map(|(dx, dz)| field.height_at(x + dx, z + dz));
            let (lo, hi) = heights
                .iter()
                .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
            (lo >= 0.8 && hi - lo <= 4.8).then_some(((hi - lo) * 4.0) as u32)
        };
        const STEP: u32 = 10;
        const TURN: u32 = 40;
        const CROSS: u32 = 400;
        let margin = 80;
        let (min_x, max_x) = (start.0.min(goal.0) - margin, start.0.max(goal.0) + margin);
        let (min_z, max_z) = (start.1.min(goal.1) - margin, start.1.max(goal.1) + margin);
        let h =
            |c: (i32, i32)| ((c.0 - goal.0).unsigned_abs() + (c.1 - goal.1).unsigned_abs()) * STEP;
        let mut open = BinaryHeap::new();
        let mut best: HashMap<((i32, i32), usize), u32> = HashMap::new();
        let mut came: HashMap<((i32, i32), usize), ((i32, i32), usize)> = HashMap::new();
        for dir in 0..4 {
            best.insert((start, dir), 0);
            open.push(Reverse((h(start), 0u32, start, dir)));
        }
        while let Some(Reverse((_, g, cell, dir))) = open.pop() {
            if best.get(&(cell, dir)).is_some_and(|&b| g > b) {
                continue;
            }
            if cell == goal && dir == goal_dir {
                let mut path = vec![(cell, dir)];
                let mut key = (cell, dir);
                while let Some(prev) = came.get(&key) {
                    path.push(*prev);
                    key = *prev;
                }
                path.reverse();
                return Some((path, g));
            }
            for (next_dir, (dx, dz)) in DIRS.iter().enumerate() {
                if (next_dir + 2) % 4 == dir && cell != start {
                    continue;
                }
                let next = (cell.0 + dx, cell.1 + dz);
                if !(min_x..=max_x).contains(&next.0) || !(min_z..=max_z).contains(&next.1) {
                    continue;
                }
                let slope = if next == goal {
                    0
                } else if own(next) {
                    match near_source_cost(next) {
                        Some(cost) => cost,
                        None => continue,
                    }
                } else {
                    match self.terrain_cost(next) {
                        Some(cost) => cost,
                        None => continue,
                    }
                };
                let axis = (next_dir % 2) as u8;
                let mut cost = STEP + slope;
                match self.used.get(&next) {
                    Some(&a) if a == axis => continue,
                    Some(_) => cost += CROSS,
                    None => {}
                }
                if cell != start && next_dir != dir {
                    cost += TURN;
                }
                let ng = g + cost;
                if best.get(&(next, next_dir)).is_none_or(|&b| ng < b) {
                    best.insert((next, next_dir), ng);
                    came.insert((next, next_dir), (cell, dir));
                    open.push(Reverse((ng + h(next), ng, next, next_dir)));
                }
            }
        }
        None
    }

    fn mark(&mut self, a: (f32, f32), c: (f32, f32)) {
        let steps = (dist(a, c) / 1.0).ceil().max(1.0) as i32;
        let axis = u8::from((c.0 - a.0).abs() < (c.1 - a.1).abs());
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let p = (a.0 + (c.0 - a.0) * t, a.1 + (c.1 - a.1) * t);
            self.used.insert((cell_of(p.0), cell_of(p.1)), axis);
        }
    }
}

fn cell_of(v: f32) -> i32 {
    (v / CELL_M).floor() as i32
}

fn cell_center(cell: (i32, i32)) -> (f32, f32) {
    (
        cell.0 as f32 * CELL_M + CELL_M / 2.0,
        cell.1 as f32 * CELL_M + CELL_M / 2.0,
    )
}

struct Line {
    relays: usize,
    conveyors: usize,
    length_m: f32,
}

/// Extracteur (avec son générateur et son poteau) sur le gisement de `resource` le plus
/// proche de l'entrée `inlet`, puis ligne de relais jusqu'à elle.
fn supply_line(
    b: &mut Builder,
    router: &mut LineRouter,
    resource: ResourceKind,
    inlet: BuildingId,
) -> Option<Line> {
    let entry = b.placed.get(inlet)?.clone();
    let back = DIRS[direction_index(entry.rotation)];
    // Point d'arrivée : quelques mètres derrière l'entrée, dans l'axe.
    let approach = (entry.x - back.0 as f32 * 8.0, entry.z - back.1 as f32 * 8.0);
    let mut candidates: Vec<&Deposit> = b
        .deposits
        .all()
        .iter()
        .filter(|d| d.kind == resource && b.sim.extractor_on(d.id).is_none())
        .collect();
    candidates.sort_by(|x, y| dist((x.x, x.z), approach).total_cmp(&dist((y.x, y.z), approach)));
    // Les gisements les plus proches, classés par coût de leur meilleur chemin.
    let mut routes: Vec<(u32, &Deposit, Vec<((i32, i32), usize)>)> = candidates
        .into_iter()
        .take(6)
        .filter_map(|deposit| {
            let goal = (cell_of(approach.0), cell_of(approach.1));
            let goal_dir = DIRS.iter().position(|d| *d == back)?;
            let (path, cost) = router.route(deposit, goal, goal_dir)?;
            Some((cost, deposit, path))
        })
        .collect();
    routes.sort_by_key(|(cost, deposit, _)| (*cost, deposit.id));
    for (_, deposit, path) in routes {
        if let Some(line) = try_line(b, router, deposit, &path, &entry, inlet, back) {
            return Some(line);
        }
    }
    None
}

/// Indice dans `DIRS` de la direction vers laquelle regarde un bâtiment de rotation `r`.
fn direction_index(rotation: u8) -> usize {
    match rotation % 4 {
        0 => 1, // -Z
        1 => 2, // -X
        2 => 3, // +Z
        _ => 0, // +X
    }
}

fn try_line(
    b: &mut Builder,
    router: &mut LineRouter,
    deposit: &Deposit,
    path: &[((i32, i32), usize)],
    entry: &crate::building::placement::PlacedBuilding,
    inlet: BuildingId,
    arrive: (i32, i32),
) -> Option<Line> {
    let goal_dir = DIRS.iter().position(|d| *d == arrive)?;
    let start = (cell_of(deposit.x), cell_of(deposit.z));
    // Coins du chemin (changements de direction), en coordonnées monde.
    let first_dir = path.get(1)?.1;
    let mut corners: Vec<((f32, f32), usize)> = Vec::new();
    for pair in path.windows(2) {
        let ((cell, d0), (_, d1)) = (pair[0], pair[1]);
        if d0 != d1 && cell != start {
            corners.push((cell_center(cell), d1));
        }
    }
    // Aligner : le premier coin sur l'axe de l'extracteur, le dernier sur celui de l'entrée.
    let target = (entry.x, entry.z);
    let origin = (deposit.x, deposit.z);
    if let Some(((x, z), _)) = corners.first_mut() {
        if DIRS[first_dir].0 != 0 {
            *z = origin.1.round();
        } else {
            *x = origin.0.round();
        }
    }
    if let Some(((x, z), _)) = corners.last_mut() {
        if arrive.0 != 0 {
            *z = target.1;
        } else {
            *x = target.0;
        }
    }

    // Extracteur tourné vers la première direction, puis son générateur et son poteau.
    let extractor = b.place(
        BuildingKind::Extractor,
        Vec3::new(
            deposit.x,
            b.field.height_at(deposit.x, deposit.z),
            deposit.z,
        ),
        rotation_facing(DIRS[first_dir]),
    )?;
    let mut placed_ids = vec![extractor];
    let Some(power) = outpost_power(b, deposit, DIRS[first_dir]) else {
        cleanup(b, &placed_ids);
        return None;
    };
    placed_ids.extend(power);

    // Relais : à chaque coin, et au plus tous les RELAY_STEP_M le long des segments.
    let mut waypoints: Vec<((f32, f32), usize)> = Vec::new();
    let mut from = (origin, first_dir);
    let ends: Vec<((f32, f32), usize)> = corners
        .iter()
        .copied()
        .chain(std::iter::once((target, goal_dir)))
        .collect();
    for (i, &(to, to_dir)) in ends.iter().enumerate() {
        let length = dist(from.0, to);
        let pieces = (length / RELAY_STEP_M).ceil().max(1.0) as usize;
        for k in 1..pieces {
            let t = k as f32 / pieces as f32;
            let p = (
                (from.0.0 + (to.0 - from.0.0) * t).round(),
                (from.0.1 + (to.1 - from.0.1) * t).round(),
            );
            waypoints.push((p, from.1));
        }
        if i + 1 < ends.len() {
            waypoints.push(((to.0.round(), to.1.round()), to_dir));
        }
        from = (to, to_dir);
    }

    let mut prev = extractor;
    let mut prev_pos = origin;
    let mut relays = 0;
    let mut conveyors = 0;
    let mut length_m = 0.0;
    let mut ok = true;
    for &(pos, dir) in &waypoints {
        match hop(b, prev, prev_pos, pos, dir, 0, &mut placed_ids) {
            Some((id, n, len)) => {
                router.mark(prev_pos, pos);
                prev = id;
                prev_pos = pos;
                relays += n;
                conveyors += n;
                length_m += len;
            }
            None => {
                ok = false;
                break;
            }
        }
    }
    // Dernier tapis : jusqu'à l'entrée de la plateforme.
    if ok {
        match b.connect(prev, inlet) {
            Ok(len) => {
                router.mark(prev_pos, target);
                conveyors += 1;
                length_m += len;
            }
            Err(_) => ok = false,
        }
    }
    if !ok {
        cleanup(b, &placed_ids);
        return None;
    }
    Some(Line {
        relays,
        conveyors,
        length_m,
    })
}

/// Pose un relais en `pos` (orienté vers `dir`) relié depuis `prev`. Si le tapis
/// traverserait le relief, un relais intermédiaire est posé d'abord (jusqu'à 4 niveaux).
/// Retourne le relais, le nombre de relais posés et la longueur de tapis.
fn hop(
    b: &mut Builder,
    prev: BuildingId,
    prev_pos: (f32, f32),
    pos: (f32, f32),
    dir: usize,
    depth: u32,
    placed_ids: &mut Vec<BuildingId>,
) -> Option<(BuildingId, usize, f32)> {
    let slide = (DIRS[dir].0 as f32, DIRS[dir].1 as f32);
    let relay = b.place_near(BuildingKind::Merger, pos, rotation_facing(DIRS[dir]), slide)?;
    match b.connect(prev, relay) {
        Ok(len) => {
            placed_ids.push(relay);
            Some((relay, 1, len))
        }
        Err(ConnectError::Terrain) if depth < 4 && dist(prev_pos, pos) > 6.0 => {
            b.remove(relay);
            let mid = (
                ((prev_pos.0 + pos.0) / 2.0).round(),
                ((prev_pos.1 + pos.1) / 2.0).round(),
            );
            let seg = (pos.0 - prev_pos.0, pos.1 - prev_pos.1);
            let seg_dir = if seg.0.abs() >= seg.1.abs() {
                if seg.0 >= 0.0 { 0 } else { 2 }
            } else if seg.1 >= 0.0 {
                3
            } else {
                1
            };
            let (a, n1, l1) = hop(b, prev, prev_pos, mid, seg_dir, depth + 1, placed_ids)?;
            let (c, n2, l2) = hop(b, a, mid, pos, dir, depth + 1, placed_ids)?;
            Some((c, n1 + n2, l1 + l2))
        }
        Err(_) => {
            b.remove(relay);
            None
        }
    }
}

/// Générateur et poteau à côté d'un extracteur, hors de l'axe de sa ligne.
fn outpost_power(
    b: &mut Builder,
    deposit: &Deposit,
    line_dir: (i32, i32),
) -> Option<Vec<BuildingId>> {
    let side = (-line_dir.1, line_dir.0);
    let back = (-line_dir.0, -line_dir.1);
    let r = deposit.radius;
    for (dir, along) in [(side, back), ((-side.0, -side.1), back), (back, side)] {
        for distance in [r + 4.0, r + 6.0, r + 8.0] {
            let g = (
                (deposit.x + dir.0 as f32 * distance).round(),
                (deposit.z + dir.1 as f32 * distance).round(),
            );
            let Some(generator) = b.place_near(
                BuildingKind::Generator,
                g,
                rotation_facing(line_dir),
                (along.0 as f32, along.1 as f32),
            ) else {
                continue;
            };
            let gp = b.placed.get(generator).map(|p| (p.x, p.z))?;
            // Poteau entre les deux, à portée de chacun.
            let mid = ((gp.0 + deposit.x) / 2.0, (gp.1 + deposit.z) / 2.0);
            let pole = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0]
                .into_iter()
                .flat_map(|k| [(k, 0.0), (0.0, k)])
                .find_map(|(kx, kz)| {
                    let p = (
                        (mid.0 + along.0 as f32 * kx + dir.0 as f32 * kz).round(),
                        (mid.1 + along.1 as f32 * kx + dir.1 as f32 * kz).round(),
                    );
                    if dist(p, gp) > POLE_REACH_M || dist(p, (deposit.x, deposit.z)) > POLE_REACH_M
                    {
                        return None;
                    }
                    let aim = Vec3::new(p.0, b.field.height_at(p.0, p.1), p.1);
                    b.place(BuildingKind::Pole, aim, 0)
                });
            match pole {
                Some(pole) => return Some(vec![generator, pole]),
                None => b.remove(generator),
            }
        }
    }
    None
}

fn cleanup(b: &mut Builder, ids: &[BuildingId]) {
    for &id in ids.iter().rev() {
        b.remove(id);
    }
}

// --- Plantes -------------------------------------------------------------------------

/// Retire les plantes sous les bâtiments et le long des tapis. Retourne leur nombre.
pub fn clear_plants(sim: &SimWorld, placed: &PlacedBuildings, plants: &mut Vegetation) -> usize {
    let mut cleared = placed.clear_plants(plants);
    for (_, c) in sim.conveyors() {
        let Some((a, e)) = placed.conveyor_ends(c.from, c.from_port, c.to, c.to_port) else {
            continue;
        };
        let steps = (a.distance(e) / 1.5).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let p = a.lerp(e, k as f32 / steps as f32);
            cleared += plants.clear_rect(p.x - 1.2, p.x + 1.2, p.z - 1.2, p.z + 1.2);
        }
    }
    cleared
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::simulation::clock::TICK_RATE_HZ;
    use crate::world::generation::{ISLAND_SIZE_M, WorldGenConfig, WorldSeed};
    use crate::world::rocks::RockConfig;

    fn island(seed: u64) -> (HeightField, RockField, DepositField) {
        let seed = WorldSeed(seed);
        let field = HeightField::generate(seed, &WorldGenConfig::new_world(ISLAND_SIZE_M));
        let rocks = RockField::generate(seed, &field, &RockConfig::default());
        let deposits = DepositField::generate_world(seed, &field, &rocks);
        (field, rocks, deposits)
    }

    /// Objets fabricables : tout sauf la biomasse (récoltée) et les minerais du catalogue
    /// (sans recette pour l'instant).
    fn craftable() -> BTreeSet<ItemKind> {
        let catalog = [
            ItemKind::Quartz,
            ItemKind::Limestone,
            ItemKind::Clay,
            ItemKind::Bauxite,
            ItemKind::Cassiterite,
            ItemKind::RockSalt,
            ItemKind::FlakeGraphite,
            ItemKind::Magnesite,
            ItemKind::Biomass,
        ];
        ItemKind::CORE_DISPLAY
            .into_iter()
            .filter(|i| !catalog.contains(i))
            .collect()
    }

    /// Fait tourner l'usine et relève tout ce qui passe sur un tapis.
    fn run(sim: &mut SimWorld, minutes: u32) -> BTreeSet<ItemKind> {
        let mut seen = BTreeSet::new();
        for tick in 0..minutes * 60 * TICK_RATE_HZ {
            sim.step();
            if tick % 10 == 0 {
                for (_, c) in sim.conveyors() {
                    seen.extend(c.items().map(|(kind, _)| kind));
                }
            }
        }
        seen
    }

    fn check(supply: Supply, minutes: u32) {
        let (field, mut rocks, deposits) = island(42);
        let mut sim = SimWorld::default();
        let mut placed = PlacedBuildings::default();
        let showcase =
            build_showcase(&field, &deposits, &mut rocks, &mut sim, &mut placed, supply).unwrap();
        println!("{showcase:?}");
        // Le décor de la porte des étoiles (vidéos) doit exister sur la graine 42.
        assert!(showcase.gate.is_some(), "aucun site pour la porte");
        // Plan vu de dessus, pour vérifier la propreté (SHOWCASE_DUMP=fichier.json).
        if let Ok(path) = std::env::var("SHOWCASE_DUMP") {
            let buildings: Vec<String> = placed
                .iter()
                .map(|(_, p)| {
                    format!(
                        "[\"{:?}\",{},{},{},{},{}]",
                        p.kind,
                        p.x,
                        p.z,
                        p.rotation,
                        p.base_y,
                        p.dims().half
                    )
                })
                .collect();
            let belts: Vec<String> = sim
                .conveyors()
                .filter_map(|(_, c)| placed.conveyor_ends(c.from, c.from_port, c.to, c.to_port))
                .map(|(a, e)| format!("[{},{},{},{},{},{}]", a.x, a.y, a.z, e.x, e.y, e.z))
                .collect();
            std::fs::write(
                format!("{path}-{supply:?}.json"),
                format!(
                    "{{\"buildings\":[{}],\"belts\":[{}]}}",
                    buildings.join(","),
                    belts.join(",")
                ),
            )
            .unwrap();
        }
        let seen = run(&mut sim, minutes);
        let missing: Vec<_> = craftable().difference(&seen).copied().collect();
        assert!(missing.is_empty(), "jamais fabriqués : {missing:?}");
        assert!(sim.deliveries().total(ItemKind::QuantumProcessor) > 0);
    }

    #[test]
    #[ignore = "île de 8 km : plusieurs secondes"]
    fn chests_showcase_makes_every_item() {
        check(Supply::Chests, 15);
    }

    #[test]
    #[ignore = "île de 8 km : plusieurs secondes"]
    fn lines_showcase_makes_every_item() {
        check(Supply::Lines, 30);
    }
}
