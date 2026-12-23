# Sauvegardes (V0.1)

> Code : `src/persistence.rs` (format, disque, en Rust pur) et `src/save.rs` (côté Bevy : F5, autosave, chargement).

## Où

| Système | Dossier |
|---|---|
| macOS | `~/Library/Application Support/Project Ascension/saves/` |
| Linux | `$XDG_DATA_HOME/project-ascension/saves/` (sinon `~/.local/share/…`) |
| Windows | `%APPDATA%\Project Ascension\saves\` |

La variable d'environnement `ASCENSION_SAVE_DIR` remplace ce dossier (tests, essais). Le chemin est rappelé en bas de l'écran titre.

Un monde = un fichier `<emplacement>.ron`, dont le nom vient du nom du monde (`Île d'Été` → `ile-d-ete.ron`, `-2` en cas de doublon).

Les **options** du joueur (souris, affichage, sauvegarde automatique) sont dans `settings.ron`, à côté du dossier `saves/` : elles valent pour tous les mondes.

## Contenu

Texte **RON** lisible, versionné :

```text
(
    version: 1,              // SAVE_VERSION
    meta: (name, seed, worldgen_version, world_size_m, biomes, creative, created_unix, saved_unix, ticks),
    player: (position, yaw, pitch, flying, inventory),
    sim: (...),              // SimWorld : bâtiments, convoyeurs, modules, inventaires, recettes, livraisons
    placed: (...),           // bâtiments posés : position, rotation, fondation
    destroyed_rocks: [...],
    harvested_plants: [...], // plantes récoltées (absent avant la végétation)
)
```

- Le **monde n'est pas stocké** : il est régénéré à partir de la seed et de la taille `world_size_m` (8192 pour les nouveaux mondes). Une sauvegarde sans ce champ est une carte de 512 m ; une taille inconnue est refusée au chargement. `biomes` (absent = `false`) dit si l'île a des biomes : les mondes créés avant la v5 n'en ont pas et gardent leur île.
- Le monde régénéré vient de la seed. Les sauvegardes worldgen v2 à v5 restent compatibles avec v6 : chaque version n'a fait qu'ajouter du contenu (ressources en v3, charbon côtier et végétation en v4, biomes des nouveaux mondes en v5, minerais du catalogue en v6) sans déplacer l'existant. Au chargement d'une ancienne partie, les plantes qui pousseraient sous un bâtiment sont retirées.
- Les **réseaux électriques** et les **réseaux de fluides** ne sont pas stockés : ils sont recalculés au chargement (`SimWorld::after_load`). Les conduites (`sim.pipes`) et les cuves des machines (`fluid_inputs`, `fluid_output`) sont des champs ajoutés avec `#[serde(default)]` : une sauvegarde d'avant les fluides se charge sans conduite et cuves vides. Les fluides s'écrivent sous leur identifiant de catalogue (`FreshWater`). Le logement de gabarit des machines à recettes (`tool`) est ajouté de la même façon : absent, il est vide.
- La **progression de l'arbre techno** se déduit des livraisons du hub : rien à stocker en plus.
- Tout est indexé par des **identifiants stables** (`BuildingId`, `RockId`, `DepositId`, `PlantId`), jamais par des entités Bevy.
- Les **objets** et les **recettes** sont écrits sous leur identifiant de catalogue (`IronPlate`, `Gear`), comme des variantes d’enum RON (`src/catalog/named.rs`). Leurs numéros en mémoire ne sont jamais enregistrés. Renommer ou supprimer un identifiant du catalogue rend illisibles les parties qui l’emploient : il faut alors une migration.

## Sûreté

- **Écriture atomique** : le fichier est écrit en `.ron.tmp`, puis l'ancienne sauvegarde devient `.ron.bak` et la nouvelle prend sa place. Une coupure pendant l'écriture laisse toujours une copie valide.
- **Sauvegarde illisible** (tronquée, modifiée à la main) : l'écran titre l'affiche avec la raison et propose « Restaurer la copie précédente ». Le fichier abîmé est conservé en `.ron.corrupt`.
- **Version plus récente** du format : refusée avec un message, jamais écrasée.

## Quand

- **F5**, ou « Sauvegarder » dans le menu pause.
- **Automatiquement** toutes les 2 minutes réelles par défaut (sauf en pause) ; réglable dans les options (jamais, 1, 2, 5 ou 10 min).
- En **revenant au menu** et en **quittant** (menu pause, Maj+Échap ou fermeture de la fenêtre).
- À la **création** d'un monde depuis l'écran titre.

Une partie lancée en ligne de commande (`--seed`, `--demo`) sans `--name` n'a pas d'emplacement : elle n'est sauvegardée qu'à la première pression sur F5.

## Jeu fermé

**Aucune production hors ligne** : la simulation reprend exactement au tick sauvegardé.

## Faire évoluer le format

Incrémenter `SAVE_VERSION` à chaque changement incompatible et ajouter une conversion depuis l'ancienne version. Aujourd'hui, une version plus ancienne est refusée (aucune n'existe encore).
