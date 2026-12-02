//! Valeurs du jeu désignées par leur identifiant de catalogue (objets, recettes).
//!
//! En mémoire, c'est un petit numéro (`Copy`, comparable, utilisable dans un `match`), propre
//! à un lancement. Sur disque, c'est l'**identifiant texte du catalogue**, écrit comme une
//! variante d'enum sans donnée (`IronPlate`), le format des sauvegardes depuis la V0.1.
//! Renommer un identifiant du catalogue casse donc les sauvegardes qui l'emploient.

use std::fmt;
use std::marker::PhantomData;

use serde::de::{self, DeserializeSeed, EnumAccess, VariantAccess, Visitor};
use serde::{Deserializer, Serializer};

/// Déclare les valeurs que le code nomme (`ItemKind::IronPlate`). Elles occupent les premiers
/// numéros, dans l'ordre donné ; le reste du catalogue vient après.
macro_rules! core_ids {
    ($type:ident: $($name:ident),* $(,)?) => {
        const _: () = {
            #[repr(u16)]
            enum Number { $($name),* }

            #[allow(non_upper_case_globals)]
            impl $type {
                $(pub const $name: $type = $type(Number::$name as u16);)*
            }
        };

        impl $type {
            /// Identifiants des valeurs nommées par le code, à leur numéro.
            pub const CORE_IDS: &'static [&'static str] = &[$(stringify!($name)),*];
        }
    };
}
pub(crate) use core_ids;

pub(crate) trait Named: Copy + 'static {
    /// Nom du type, pour serde.
    const TYPE: &'static str;
    fn number(self) -> u16;
    fn id(self) -> &'static str;
    fn from_id(id: &str) -> Option<Self>;
    /// Tous les identifiants connus, à leur numéro.
    fn ids() -> &'static [&'static str];
}

pub(crate) fn serialize<T: Named, S: Serializer>(
    value: T,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_unit_variant(T::TYPE, u32::from(value.number()), value.id())
}

pub(crate) fn deserialize<'de, T: Named, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    deserializer.deserialize_enum(T::TYPE, T::ids(), EnumVisitor(PhantomData))
}

struct EnumVisitor<T>(PhantomData<T>);

impl<'de, T: Named> Visitor<'de> for EnumVisitor<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "un identifiant {} du catalogue", T::TYPE)
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<T, A::Error> {
        let (value, variant) = data.variant_seed(Identifier(PhantomData))?;
        variant.unit_variant()?;
        Ok(value)
    }
}

struct Identifier<T>(PhantomData<T>);

impl<'de, T: Named> DeserializeSeed<'de> for Identifier<T> {
    type Value = T;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<T, D::Error> {
        deserializer.deserialize_identifier(self)
    }
}

impl<'de, T: Named> Visitor<'de> for Identifier<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "un identifiant {} du catalogue", T::TYPE)
    }

    fn visit_str<E: de::Error>(self, id: &str) -> Result<T, E> {
        T::from_id(id).ok_or_else(|| de::Error::unknown_variant(id, T::ids()))
    }
}
