//! Objets, piles et inventaires, en Rust pur.
//!
//! Invariant central : **conservation des objets**. Un transfert retire exactement ce
//! qu'il ajoute, jamais plus que la place disponible ; rien n'est dupliqué ni perdu.

use std::fmt;

use crate::catalog::game;
use crate::catalog::named::{self, Named, core_ids};
use crate::world::deposits::ResourceKind;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Objets transportables : tous ceux du catalogue qui voyagent sur tapis. Le code en nomme
/// quelques-uns (`ItemKind::IronPlate`) ; les autres n'existent que dans les données.
/// Voir [`crate::catalog::named`] : les sauvegardes écrivent l'identifiant du catalogue.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemKind(pub(crate) u16);

// L'ordre fixe les numéros, donc l'ordre de tri : ajouter à la fin.
core_ids! { ItemKind:
    IronOre, CopperOre, GoldOre, Stone, Coal, CrudeOil, UraniumOre, IronPlate, CopperPlate,
    GoldPlate, StoneBrick, Carbon, SteelPlate, Plastic, UraniumPlate, UraniumFuelRod,
    NuclearCore, FusionCore, QuantumProcessor, IronGear, CopperWire, Circuit, AdvancedCircuit,
    Battery, PowerCell, CrushedIronOre, CrushedCopperOre, IronRod, ElectricMotor, Biomass,
    Quartz, Limestone, Clay, Bauxite, Cassiterite, RockSalt, FlakeGraphite, Magnesite,
}

impl Named for ItemKind {
    const TYPE: &'static str = "ItemKind";

    fn number(self) -> u16 {
        self.0
    }

    fn id(self) -> &'static str {
        // Les objets nommés par le code ne lisent pas le catalogue : le contrôle de
        // chargement peut les afficher avant qu'il soit installé.
        match Self::CORE_IDS.get(usize::from(self.0)) {
            Some(id) => id,
            None => game::item_id(self),
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        game::item_by_id(id)
    }

    fn ids() -> &'static [&'static str] {
        game::item_ids()
    }
}

impl fmt::Debug for ItemKind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.id())
    }
}

impl Serialize for ItemKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        named::serialize(*self, serializer)
    }
}

impl<'de> Deserialize<'de> for ItemKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        named::deserialize(deserializer)
    }
}

impl ItemKind {
    /// Objets nommés par le code, dans leur ordre d'affichage.
    pub(crate) const CORE_DISPLAY: [ItemKind; 38] = [
        ItemKind::Biomass,
        ItemKind::IronOre,
        ItemKind::CopperOre,
        ItemKind::GoldOre,
        ItemKind::Stone,
        ItemKind::Coal,
        ItemKind::CrudeOil,
        ItemKind::UraniumOre,
        ItemKind::Quartz,
        ItemKind::Limestone,
        ItemKind::Clay,
        ItemKind::Bauxite,
        ItemKind::Cassiterite,
        ItemKind::RockSalt,
        ItemKind::FlakeGraphite,
        ItemKind::Magnesite,
        ItemKind::CrushedIronOre,
        ItemKind::CrushedCopperOre,
        ItemKind::IronPlate,
        ItemKind::CopperPlate,
        ItemKind::GoldPlate,
        ItemKind::StoneBrick,
        ItemKind::Carbon,
        ItemKind::SteelPlate,
        ItemKind::Plastic,
        ItemKind::UraniumPlate,
        ItemKind::UraniumFuelRod,
        ItemKind::NuclearCore,
        ItemKind::FusionCore,
        ItemKind::QuantumProcessor,
        ItemKind::IronRod,
        ItemKind::IronGear,
        ItemKind::ElectricMotor,
        ItemKind::CopperWire,
        ItemKind::Circuit,
        ItemKind::AdvancedCircuit,
        ItemKind::Battery,
        ItemKind::PowerCell,
    ];

    /// Tous les objets du jeu, dans un ordre fixe (affichage des totaux) : ceux que le
    /// code nomme d'abord, puis le reste du catalogue.
    pub fn all() -> impl Iterator<Item = ItemKind> {
        game::all_items().iter().copied()
    }

    /// Identifiant du catalogue, aussi écrit dans les sauvegardes.
    pub fn id(self) -> &'static str {
        Named::id(self)
    }

    /// Couleur (sRGB) d'un objet qui n'en a pas de choisie : stable, tirée de son identifiant.
    pub fn generated_rgb(self) -> [f32; 3] {
        // FNV-1a : indépendant du numéro, qui peut changer quand le catalogue grandit.
        let hash = self.id().bytes().fold(0x811c_9dc5_u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
        let channel = |shift: u32| 0.30 + ((hash >> shift) & 0xff) as f32 / 255.0 * 0.55;
        [channel(0), channel(8), channel(16)]
    }

    /// Minerai extrait d'un gisement de cette ressource (`None` pour une poche de gaz).
    pub fn ore_of(resource: ResourceKind) -> Option<Self> {
        Some(match resource {
            ResourceKind::Iron => ItemKind::IronOre,
            ResourceKind::Copper => ItemKind::CopperOre,
            ResourceKind::Gold => ItemKind::GoldOre,
            ResourceKind::Stone => ItemKind::Stone,
            ResourceKind::Coal => ItemKind::Coal,
            ResourceKind::Oil => ItemKind::CrudeOil,
            ResourceKind::Uranium => ItemKind::UraniumOre,
            ResourceKind::Quartz => ItemKind::Quartz,
            ResourceKind::Limestone => ItemKind::Limestone,
            ResourceKind::Clay => ItemKind::Clay,
            ResourceKind::Bauxite => ItemKind::Bauxite,
            ResourceKind::Cassiterite => ItemKind::Cassiterite,
            ResourceKind::RockSalt => ItemKind::RockSalt,
            ResourceKind::Graphite => ItemKind::FlakeGraphite,
            ResourceKind::Magnesite => ItemKind::Magnesite,
            ResourceKind::Helium => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            ItemKind::IronOre => "minerai de fer",
            ItemKind::CopperOre => "minerai de cuivre",
            ItemKind::GoldOre => "minerai d'or",
            ItemKind::Stone => "pierre",
            ItemKind::Coal => "charbon",
            ItemKind::CrudeOil => "pétrole brut",
            ItemKind::UraniumOre => "minerai d'uranium",
            ItemKind::IronPlate => "plaque de fer",
            ItemKind::CopperPlate => "plaque de cuivre",
            ItemKind::GoldPlate => "plaque d'or",
            ItemKind::StoneBrick => "brique de pierre",
            ItemKind::Carbon => "carbone",
            ItemKind::SteelPlate => "plaque d'acier",
            ItemKind::Plastic => "plastique",
            ItemKind::UraniumPlate => "plaque d'uranium",
            ItemKind::UraniumFuelRod => "barre de combustible à l'uranium",
            ItemKind::NuclearCore => "cœur nucléaire",
            ItemKind::FusionCore => "cœur de fusion",
            ItemKind::QuantumProcessor => "processeur quantique",
            ItemKind::IronGear => "engrenage",
            ItemKind::CopperWire => "fil de cuivre",
            ItemKind::Circuit => "circuit",
            ItemKind::AdvancedCircuit => "circuit avancé",
            ItemKind::Battery => "batterie",
            ItemKind::PowerCell => "cellule énergétique",
            ItemKind::CrushedIronOre => "minerai de fer broyé",
            ItemKind::CrushedCopperOre => "minerai de cuivre broyé",
            ItemKind::IronRod => "tige de fer",
            ItemKind::ElectricMotor => "moteur électrique",
            ItemKind::Biomass => "biomasse",
            ItemKind::Quartz => "quartz",
            ItemKind::Limestone => "calcaire",
            ItemKind::Clay => "argile",
            ItemKind::Bauxite => "bauxite",
            ItemKind::Cassiterite => "cassitérite",
            ItemKind::RockSalt => "sel gemme",
            ItemKind::FlakeGraphite => "graphite en paillettes",
            ItemKind::Magnesite => "magnésite",
            _ => game::item_name(self),
        }
    }

    /// Quantité accordée : « 1 minerai de fer », « 3 minerais de fer ».
    pub fn quantity(self, count: u32) -> String {
        let (singular, plural) = match self {
            ItemKind::IronOre => ("minerai de fer", "minerais de fer"),
            ItemKind::CopperOre => ("minerai de cuivre", "minerais de cuivre"),
            ItemKind::GoldOre => ("minerai d'or", "minerais d'or"),
            ItemKind::Stone => ("pierre", "pierres"),
            ItemKind::Coal => ("charbon", "charbons"),
            ItemKind::CrudeOil => ("baril de pétrole brut", "barils de pétrole brut"),
            ItemKind::UraniumOre => ("minerai d'uranium", "minerais d'uranium"),
            ItemKind::IronPlate => ("plaque de fer", "plaques de fer"),
            ItemKind::CopperPlate => ("plaque de cuivre", "plaques de cuivre"),
            ItemKind::GoldPlate => ("plaque d'or", "plaques d'or"),
            ItemKind::StoneBrick => ("brique de pierre", "briques de pierre"),
            ItemKind::Carbon => ("bloc de carbone", "blocs de carbone"),
            ItemKind::SteelPlate => ("plaque d'acier", "plaques d'acier"),
            ItemKind::Plastic => ("unité de plastique", "unités de plastique"),
            ItemKind::UraniumPlate => ("plaque d'uranium", "plaques d'uranium"),
            ItemKind::UraniumFuelRod => (
                "barre de combustible à l'uranium",
                "barres de combustible à l'uranium",
            ),
            ItemKind::NuclearCore => ("cœur nucléaire", "cœurs nucléaires"),
            ItemKind::FusionCore => ("cœur de fusion", "cœurs de fusion"),
            ItemKind::QuantumProcessor => ("processeur quantique", "processeurs quantiques"),
            ItemKind::IronGear => ("engrenage", "engrenages"),
            ItemKind::CopperWire => ("fil de cuivre", "fils de cuivre"),
            ItemKind::Circuit => ("circuit", "circuits"),
            ItemKind::AdvancedCircuit => ("circuit avancé", "circuits avancés"),
            ItemKind::Battery => ("batterie", "batteries"),
            ItemKind::PowerCell => ("cellule énergétique", "cellules énergétiques"),
            ItemKind::CrushedIronOre => ("minerai de fer broyé", "minerais de fer broyés"),
            ItemKind::CrushedCopperOre => ("minerai de cuivre broyé", "minerais de cuivre broyés"),
            ItemKind::IronRod => ("tige de fer", "tiges de fer"),
            ItemKind::ElectricMotor => ("moteur électrique", "moteurs électriques"),
            ItemKind::Biomass => ("biomasse", "biomasses"),
            ItemKind::Quartz => ("quartz", "quartz"),
            ItemKind::Limestone => ("calcaire", "calcaires"),
            ItemKind::Clay => ("argile", "argiles"),
            ItemKind::Bauxite => ("bauxite", "bauxites"),
            ItemKind::Cassiterite => ("cassitérite", "cassitérites"),
            ItemKind::RockSalt => ("bloc de sel gemme", "blocs de sel gemme"),
            ItemKind::FlakeGraphite => (
                "lot de graphite en paillettes",
                "lots de graphite en paillettes",
            ),
            ItemKind::Magnesite => ("magnésite", "magnésites"),
            // Pluriel et genre inconnus : une tournure qui s'en passe.
            _ => return format!("{count} × {}", self.name()),
        };
        format!("{count} {}", if count > 1 { plural } else { singular })
    }

    /// Accorde un participe passé avec ce type d'objet : `agree(2, "récupéré")` donne
    /// « récupérés » pour du minerai et « récupérées » pour des plaques.
    pub fn agree(self, count: u32, participle: &str) -> String {
        let feminine = matches!(
            self,
            ItemKind::IronPlate
                | ItemKind::CopperPlate
                | ItemKind::GoldPlate
                | ItemKind::StoneBrick
                | ItemKind::SteelPlate
                | ItemKind::Plastic
                | ItemKind::UraniumPlate
                | ItemKind::UraniumFuelRod
                | ItemKind::Battery
                | ItemKind::PowerCell
                | ItemKind::IronRod
                | ItemKind::Biomass
                | ItemKind::Clay
                | ItemKind::Bauxite
                | ItemKind::Cassiterite
                | ItemKind::Magnesite
        );
        format!(
            "{participle}{}{}",
            if feminine { "e" } else { "" },
            if count > 1 { "s" } else { "" }
        )
    }

    /// Abréviation affichée dans les cases d'inventaire.
    pub fn symbol(self) -> &'static str {
        match self {
            ItemKind::IronOre => "Fe",
            ItemKind::CopperOre => "Cu",
            ItemKind::GoldOre => "Au",
            ItemKind::Stone => "St",
            ItemKind::Coal => "C",
            ItemKind::CrudeOil => "Oil",
            ItemKind::UraniumOre => "U",
            ItemKind::IronPlate => "Pl.Fe",
            ItemKind::CopperPlate => "Pl.Cu",
            ItemKind::GoldPlate => "Pl.Au",
            ItemKind::StoneBrick => "Briq.",
            ItemKind::Carbon => "Carb.",
            ItemKind::SteelPlate => "Pl.Ac",
            ItemKind::Plastic => "Plast.",
            ItemKind::UraniumPlate => "Pl.U",
            ItemKind::UraniumFuelRod => "U.Rod",
            ItemKind::NuclearCore => "N.Core",
            ItemKind::FusionCore => "F.Core",
            ItemKind::QuantumProcessor => "Q.CPU",
            ItemKind::IronGear => "Eng.",
            ItemKind::CopperWire => "Fil",
            ItemKind::Circuit => "Circ.",
            ItemKind::AdvancedCircuit => "Circ.+",
            ItemKind::Battery => "Batt.",
            ItemKind::PowerCell => "Cell.",
            ItemKind::CrushedIronOre => "Fe br.",
            ItemKind::CrushedCopperOre => "Cu br.",
            ItemKind::IronRod => "Tige",
            ItemKind::ElectricMotor => "Mot.",
            ItemKind::Biomass => "Bio",
            ItemKind::Quartz => "Qz",
            ItemKind::Limestone => "Calc.",
            ItemKind::Clay => "Arg.",
            ItemKind::Bauxite => "Baux.",
            ItemKind::Cassiterite => "Cass.",
            ItemKind::RockSalt => "Sel",
            ItemKind::FlakeGraphite => "Graph.",
            ItemKind::Magnesite => "Magn.",
            _ => game::item_symbol(self),
        }
    }

    /// Nombre maximal d'objets par case.
    pub fn stack_size(self) -> u32 {
        100
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemStack {
    pub kind: ItemKind,
    pub count: u32,
}

/// Inventaire à cases (celui du joueur) : chaque case contient au plus une pile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    slots: Vec<Option<ItemStack>>,
}

impl Inventory {
    pub fn new(slot_count: usize) -> Self {
        Self {
            slots: vec![None; slot_count],
        }
    }

    pub fn slots(&self) -> &[Option<ItemStack>] {
        &self.slots
    }

    /// Agrandit l'inventaire jusqu'à `slot_count` cases (ne réduit jamais).
    /// Retourne `true` si des cases ont été ajoutées.
    pub fn expand_to(&mut self, slot_count: usize) -> bool {
        if slot_count > self.slots.len() {
            self.slots.resize(slot_count, None);
            true
        } else {
            false
        }
    }

    pub fn count(&self, kind: ItemKind) -> u32 {
        self.slots
            .iter()
            .flatten()
            .filter(|s| s.kind == kind)
            .map(|s| s.count)
            .sum()
    }

    /// Nombre d'objets de ce type que l'inventaire peut encore accueillir.
    pub fn space_for(&self, kind: ItemKind) -> u32 {
        self.slots
            .iter()
            .map(|slot| match slot {
                None => kind.stack_size(),
                Some(s) if s.kind == kind => kind.stack_size() - s.count,
                Some(_) => 0,
            })
            .sum()
    }

    /// Ajoute jusqu'à `amount` objets : complète d'abord les piles existantes, puis
    /// remplit les cases vides dans l'ordre. Retourne le nombre réellement ajouté.
    pub fn add(&mut self, kind: ItemKind, amount: u32) -> u32 {
        let mut left = amount;
        for stack in self.slots.iter_mut().flatten() {
            if left == 0 {
                break;
            }
            if stack.kind == kind {
                let moved = left.min(kind.stack_size() - stack.count);
                stack.count += moved;
                left -= moved;
            }
        }
        for slot in self.slots.iter_mut().filter(|s| s.is_none()) {
            if left == 0 {
                break;
            }
            let moved = left.min(kind.stack_size());
            *slot = Some(ItemStack { kind, count: moved });
            left -= moved;
        }
        amount - left
    }

    pub fn slot(&self, index: usize) -> Option<ItemStack> {
        self.slots.get(index).copied().flatten()
    }

    /// Place disponible dans la case `index` pour ce type (0 si elle contient un autre type).
    pub fn space_at(&self, index: usize, kind: ItemKind) -> u32 {
        match self.slots.get(index) {
            Some(None) => kind.stack_size(),
            Some(Some(s)) if s.kind == kind => kind.stack_size() - s.count,
            _ => 0,
        }
    }

    /// Ajoute dans la case `index` uniquement ; retourne le nombre ajouté.
    pub fn add_at(&mut self, index: usize, kind: ItemKind, amount: u32) -> u32 {
        let added = amount.min(self.space_at(index, kind));
        if added > 0 {
            let count = self.slot(index).map_or(0, |s| s.count) + added;
            self.slots[index] = Some(ItemStack { kind, count });
        }
        added
    }

    /// Retire jusqu'à `amount` objets de la case `index` ; retourne le nombre retiré.
    pub fn take_at(&mut self, index: usize, amount: u32) -> u32 {
        let Some(Some(stack)) = self.slots.get_mut(index) else {
            return 0;
        };
        let taken = amount.min(stack.count);
        stack.count -= taken;
        if stack.count == 0 {
            self.slots[index] = None;
        }
        taken
    }

    /// Glisser-déposer d'une case vers une autre du même inventaire :
    /// déplace si la cible est vide, complète si même type, échange sinon.
    pub fn move_within(&mut self, from: usize, to: usize) {
        if from == to || from >= self.slots.len() || to >= self.slots.len() {
            return;
        }
        let (low, high) = (from.min(to), from.max(to));
        let (head, tail) = self.slots.split_at_mut(high);
        let (a, b) = (&mut head[low], &mut tail[0]);
        if from < to {
            merge_or_swap(a, b);
        } else {
            merge_or_swap(b, a);
        }
    }

    /// Comme `move_part`, dans le même inventaire.
    pub fn move_part_within(&mut self, from: usize, to: usize, amount: u32) -> u32 {
        let Some(stack) = self.slot(from).filter(|_| from != to) else {
            return 0;
        };
        let wanted = amount.min(self.space_at(to, stack.kind));
        let taken = self.take_at(from, wanted);
        let added = self.add_at(to, stack.kind, taken);
        debug_assert_eq!(taken, added, "conservation des objets");
        added
    }

    /// Retire jusqu'à `amount` objets de ce type (des dernières cases vers les premières).
    /// Retourne le nombre réellement retiré.
    pub fn remove(&mut self, kind: ItemKind, amount: u32) -> u32 {
        let mut left = amount;
        for slot in self.slots.iter_mut().rev() {
            if left == 0 {
                break;
            }
            if let Some(stack) = slot
                && stack.kind == kind
            {
                let moved = left.min(stack.count);
                stack.count -= moved;
                left -= moved;
                if stack.count == 0 {
                    *slot = None;
                }
            }
        }
        amount - left
    }
}

/// Glisser-déposer d'une case d'un inventaire vers une case d'un autre.
pub fn move_between(from: &mut Inventory, from_index: usize, to: &mut Inventory, to_index: usize) {
    if let (Some(a), Some(b)) = (from.slots.get_mut(from_index), to.slots.get_mut(to_index)) {
        merge_or_swap(a, b);
    }
}

/// Déplace au plus `amount` objets d'une case vers une autre, vide ou du même type ; jamais
/// d'échange. Retourne le nombre déplacé.
pub fn move_part(
    from: &mut Inventory,
    from_index: usize,
    to: &mut Inventory,
    to_index: usize,
    amount: u32,
) -> u32 {
    let Some(stack) = from.slot(from_index) else {
        return 0;
    };
    let wanted = amount.min(to.space_at(to_index, stack.kind));
    let taken = from.take_at(from_index, wanted);
    let added = to.add_at(to_index, stack.kind, taken);
    debug_assert_eq!(taken, added, "conservation des objets");
    added
}

/// Règle commune du glisser-déposer entre deux cases :
/// cible vide → déplacement ; même type → on complète la cible ; sinon → échange.
fn merge_or_swap(src: &mut Option<ItemStack>, dst: &mut Option<ItemStack>) {
    match (src.as_mut(), dst.as_mut()) {
        (None, _) => {}
        (Some(_), None) => *dst = src.take(),
        (Some(s), Some(d)) if s.kind == d.kind => {
            let moved = s.count.min(d.kind.stack_size() - d.count);
            d.count += moved;
            s.count -= moved;
            if s.count == 0 {
                *src = None;
            }
        }
        (Some(_), Some(_)) => std::mem::swap(src, dst),
    }
}

/// Emplacement de machine borné, qui contient un seul type d'objet à la fois.
/// Vide, il accepte n'importe quel type ; il oublie son type dès qu'il est vidé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineSlot {
    stack: Option<ItemStack>,
    capacity: u32,
}

impl MachineSlot {
    pub fn new(capacity: u32) -> Self {
        Self {
            stack: None,
            capacity,
        }
    }

    pub fn stack(&self) -> Option<ItemStack> {
        self.stack
    }

    pub fn kind(&self) -> Option<ItemKind> {
        self.stack.map(|s| s.kind)
    }

    pub fn count(&self) -> u32 {
        self.stack.map_or(0, |s| s.count)
    }

    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Place disponible pour ce type (0 si l'emplacement contient un autre type).
    pub fn space_for(&self, kind: ItemKind) -> u32 {
        match self.stack {
            None => self.capacity,
            Some(s) if s.kind == kind => self.capacity - s.count,
            Some(_) => 0,
        }
    }

    /// Ajoute jusqu'à `amount` objets ; retourne le nombre réellement ajouté.
    pub fn insert(&mut self, kind: ItemKind, amount: u32) -> u32 {
        let added = amount.min(self.space_for(kind));
        if added > 0 {
            let count = self.count() + added;
            self.stack = Some(ItemStack { kind, count });
        }
        added
    }

    /// Retire jusqu'à `amount` objets ; retourne le nombre réellement retiré.
    pub fn take(&mut self, amount: u32) -> u32 {
        let Some(stack) = &mut self.stack else {
            return 0;
        };
        let taken = amount.min(stack.count);
        stack.count -= taken;
        if stack.count == 0 {
            self.stack = None;
        }
        taken
    }
}

/// Inventaire borné d'un seul type d'objet (entrée ou sortie de machine).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemBuffer {
    kind: ItemKind,
    count: u32,
    capacity: u32,
}

impl ItemBuffer {
    pub fn new(kind: ItemKind, capacity: u32) -> Self {
        Self {
            kind,
            count: 0,
            capacity,
        }
    }

    pub fn kind(&self) -> ItemKind {
        self.kind
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    pub fn is_full(&self) -> bool {
        self.count >= self.capacity
    }

    /// Ajoute jusqu'à `amount` objets ; retourne le nombre réellement ajouté.
    pub fn add(&mut self, amount: u32) -> u32 {
        let added = amount.min(self.capacity - self.count);
        self.count += added;
        added
    }

    /// Retire jusqu'à `amount` objets ; retourne le nombre réellement retiré.
    pub fn take(&mut self, amount: u32) -> u32 {
        let taken = amount.min(self.count);
        self.count -= taken;
        taken
    }

    /// Retire tout ; retourne le nombre retiré.
    pub fn take_all(&mut self) -> u32 {
        std::mem::take(&mut self.count)
    }
}

/// Déplace le plus d'objets possible d'un tampon vers un inventaire.
/// Retourne le nombre déplacé ; ce qui ne rentre pas reste dans le tampon.
pub fn transfer(from: &mut ItemBuffer, to: &mut Inventory) -> u32 {
    let wanted = from.count().min(to.space_for(from.kind()));
    let taken = from.take(wanted);
    let added = to.add(from.kind(), taken);
    debug_assert_eq!(taken, added, "conservation des objets");
    added
}

/// Déplace le plus d'objets possible d'un emplacement de machine vers un inventaire.
pub fn take_from_slot(from: &mut MachineSlot, to: &mut Inventory) -> u32 {
    let Some(kind) = from.kind() else {
        return 0;
    };
    let wanted = from.count().min(to.space_for(kind));
    let taken = from.take(wanted);
    let added = to.add(kind, taken);
    debug_assert_eq!(taken, added, "conservation des objets");
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_stack_moves_without_swapping_or_losing_anything() {
        let mut inv = Inventory::new(3);
        inv.add_at(0, ItemKind::IronOre, 7);
        inv.add_at(2, ItemKind::CopperOre, 4);
        // Moitié arrondie au-dessus : 4 sur 7.
        assert_eq!(inv.move_part_within(0, 1, 7_u32.div_ceil(2)), 4);
        assert_eq!(inv.slot(0).unwrap().count, 3);
        assert_eq!(inv.slot(1).unwrap().count, 4);
        // Vers une case d'un autre type : rien ne bouge, pas d'échange.
        assert_eq!(inv.move_part_within(0, 2, 2), 0);
        assert_eq!(inv.slot(2).unwrap().kind, ItemKind::CopperOre);
        assert_eq!(inv.move_part_within(0, 0, 2), 0, "même case");

        let mut chest = Inventory::new(2);
        assert_eq!(move_part(&mut inv, 1, &mut chest, 0, 1), 1);
        assert_eq!(
            move_part(&mut inv, 1, &mut chest, 0, 10),
            3,
            "pas plus que la pile"
        );
        assert!(inv.slot(1).is_none());
        assert_eq!(
            inv.count(ItemKind::IronOre) + chest.count(ItemKind::IronOre),
            7
        );
    }

    #[test]
    fn add_fills_existing_stacks_before_empty_slots() {
        let mut inv = Inventory::new(3);
        assert_eq!(inv.add(ItemKind::IronOre, 30), 30);
        assert_eq!(inv.add(ItemKind::CopperOre, 10), 10);
        assert_eq!(inv.add(ItemKind::IronOre, 80), 80);
        // 30 + 70 dans la 1re case, 10 dans la 3e (la 2e contient le cuivre).
        assert_eq!(
            inv.slots(),
            [
                Some(ItemStack {
                    kind: ItemKind::IronOre,
                    count: 100
                }),
                Some(ItemStack {
                    kind: ItemKind::CopperOre,
                    count: 10
                }),
                Some(ItemStack {
                    kind: ItemKind::IronOre,
                    count: 10
                }),
            ]
        );
        assert_eq!(inv.count(ItemKind::IronOre), 110);
    }

    #[test]
    fn add_stops_when_full() {
        let mut inv = Inventory::new(2);
        assert_eq!(inv.space_for(ItemKind::IronOre), 200);
        assert_eq!(inv.add(ItemKind::IronOre, 250), 200);
        assert_eq!(inv.space_for(ItemKind::IronOre), 0);
        assert_eq!(inv.add(ItemKind::CopperOre, 1), 0);
    }

    #[test]
    fn transfer_conserves_items() {
        let mut buffer = ItemBuffer::new(ItemKind::IronOre, 50);
        buffer.add(50);
        let mut inv = Inventory::new(1);
        inv.add(ItemKind::IronOre, 80); // place pour 20 seulement

        let before = buffer.count() + inv.count(ItemKind::IronOre);
        assert_eq!(transfer(&mut buffer, &mut inv), 20);
        assert_eq!(buffer.count(), 30, "le reste attend dans la machine");
        assert_eq!(buffer.count() + inv.count(ItemKind::IronOre), before);
    }

    #[test]
    fn transfer_into_a_full_inventory_moves_nothing() {
        let mut buffer = ItemBuffer::new(ItemKind::CopperOre, 50);
        buffer.add(12);
        let mut inv = Inventory::new(1);
        inv.add(ItemKind::IronOre, 5);
        assert_eq!(transfer(&mut buffer, &mut inv), 0);
        assert_eq!(buffer.count(), 12);
    }

    #[test]
    fn remove_takes_from_the_last_slots_and_frees_them() {
        let mut inv = Inventory::new(3);
        inv.add(ItemKind::IronOre, 150);
        assert_eq!(inv.remove(ItemKind::IronOre, 60), 60);
        assert_eq!(inv.count(ItemKind::IronOre), 90);
        assert_eq!(inv.slots()[1], None, "la 2e case (50) a été vidée");
        assert_eq!(inv.remove(ItemKind::IronOre, 500), 90);
        assert_eq!(inv.remove(ItemKind::CopperOre, 1), 0);
    }

    #[test]
    fn machine_slot_holds_one_kind_and_forgets_it_when_empty() {
        let mut slot = MachineSlot::new(10);
        assert_eq!(slot.insert(ItemKind::IronOre, 4), 4);
        assert_eq!(slot.insert(ItemKind::CopperOre, 4), 0, "autre type refusé");
        assert_eq!(slot.insert(ItemKind::IronOre, 20), 6);
        assert_eq!(slot.take(10), 10);
        assert_eq!(slot.kind(), None);
        assert_eq!(slot.insert(ItemKind::CopperOre, 3), 3);
    }

    #[test]
    fn slot_transfers_conserve_items() {
        let mut inv = Inventory::new(1);
        inv.add(ItemKind::IronOre, 70);
        let mut slot = MachineSlot::new(50);
        let removed = inv.remove(ItemKind::IronOre, slot.space_for(ItemKind::IronOre));
        assert_eq!(slot.insert(ItemKind::IronOre, removed), 50);
        assert_eq!(inv.count(ItemKind::IronOre) + slot.count(), 70);

        // L'unique case est remplie de cuivre : plus de place pour le fer.
        inv.remove(ItemKind::IronOre, 20);
        inv.add(ItemKind::CopperOre, 100);
        assert_eq!(take_from_slot(&mut slot, &mut inv), 0);
        assert_eq!(slot.count(), 50, "rien n'a quitté la machine");

        inv.remove(ItemKind::CopperOre, 100);
        assert_eq!(take_from_slot(&mut slot, &mut inv), 50);
        assert_eq!(inv.count(ItemKind::IronOre), 50);
        assert_eq!(slot.kind(), None);
    }

    #[test]
    fn quantities_agree_in_number() {
        assert_eq!(ItemKind::IronOre.quantity(0), "0 minerai de fer");
        assert_eq!(ItemKind::IronOre.quantity(1), "1 minerai de fer");
        assert_eq!(ItemKind::CopperOre.quantity(12), "12 minerais de cuivre");
    }

    fn stack(kind: ItemKind, count: u32) -> Option<ItemStack> {
        Some(ItemStack { kind, count })
    }

    #[test]
    fn drag_moves_merges_or_swaps() {
        let mut inv = Inventory::new(4);
        inv.add_at(0, ItemKind::IronOre, 70);
        inv.add_at(1, ItemKind::IronOre, 50);
        inv.add_at(2, ItemKind::CopperOre, 5);

        inv.move_within(0, 3); // vers une case vide : déplacement
        assert_eq!(
            (inv.slot(0), inv.slot(3)),
            (None, stack(ItemKind::IronOre, 70))
        );
        inv.move_within(1, 3); // même type : on complète jusqu'à 100
        assert_eq!(
            (inv.slot(1), inv.slot(3)),
            (stack(ItemKind::IronOre, 20), stack(ItemKind::IronOre, 100))
        );
        inv.move_within(2, 1); // types différents : échange
        assert_eq!(
            (inv.slot(1), inv.slot(2)),
            (stack(ItemKind::CopperOre, 5), stack(ItemKind::IronOre, 20))
        );
        assert_eq!(inv.count(ItemKind::IronOre), 120, "rien de perdu");
    }

    #[test]
    fn drag_between_two_inventories_conserves_items() {
        let mut player = Inventory::new(2);
        let mut chest = Inventory::new(2);
        player.add_at(0, ItemKind::IronPlate, 30);
        chest.add_at(1, ItemKind::IronPlate, 90);
        move_between(&mut player, 0, &mut chest, 1);
        assert_eq!(chest.slot(1), stack(ItemKind::IronPlate, 100));
        assert_eq!(player.slot(0), stack(ItemKind::IronPlate, 20));
        assert_eq!(
            player.count(ItemKind::IronPlate) + chest.count(ItemKind::IronPlate),
            120
        );
    }

    #[test]
    fn slot_level_add_and_take_respect_kind_and_size() {
        let mut inv = Inventory::new(2);
        assert_eq!(inv.add_at(0, ItemKind::IronOre, 150), 100);
        assert_eq!(inv.add_at(0, ItemKind::CopperOre, 1), 0);
        assert_eq!(inv.space_at(1, ItemKind::CopperOre), 100);
        assert_eq!(inv.take_at(0, 30), 30);
        assert_eq!(inv.take_at(1, 5), 0);
        assert_eq!(inv.take_at(0, 500), 70);
        assert_eq!(inv.slot(0), None);
    }

    #[test]
    fn participles_agree_in_gender_and_number() {
        assert_eq!(ItemKind::IronOre.agree(1, "récupéré"), "récupéré");
        assert_eq!(ItemKind::IronOre.agree(4, "déposé"), "déposés");
        assert_eq!(ItemKind::IronPlate.agree(1, "récupéré"), "récupérée");
        assert_eq!(ItemKind::CopperPlate.agree(12, "récupéré"), "récupérées");
    }

    #[test]
    fn buffer_is_bounded() {
        let mut buffer = ItemBuffer::new(ItemKind::CopperOre, 5);
        assert_eq!(buffer.add(3), 3);
        assert_eq!(buffer.add(10), 2);
        assert!(buffer.is_full());
        assert_eq!(buffer.take(2), 2);
        assert_eq!(buffer.take_all(), 3);
        assert_eq!(buffer.take(1), 0);
    }
}
