# Project Ascension

Sandbox industriel 3D en Rust ([Bevy](https://bevy.org) 0.20) : exploration, construction et automatisation sur une carte procédurale.

> **Statut :** **V0.1** : terrain, sept ressources, énergie, modules, convoyeurs, hub, simulation hors champ, **sauvegardes** (plusieurs mondes), **écran titre** et **arbre techno à 18 recherches en branches**.
> Feuille de route complète : [`TODO.md`](TODO.md).

## Installation

1. Installer Rust via [rustup](https://rustup.rs) (version minimale : **1.97.1**, imposée par Bevy 0.20) :

   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

2. Cloner le dépôt puis, depuis sa racine :

   ```bash
   cargo dev
   ```

   La première compilation de Bevy prend plusieurs minutes ; les suivantes sont rapides.

Sur Linux, Bevy demande aussi quelques bibliothèques système (`libasound2-dev`, `libudev-dev`, `libwayland-dev`, `libxkbcommon-dev`).

## Jouer

`cargo dev` ouvre l'**écran titre** : reprendre un monde sauvegardé, ou en créer un (nom, seed facultative, mode normal ou créatif). Un nouveau monde est une **île de 8 × 8 km** ; les parties plus anciennes gardent leur carte de 512 m. `cargo dev -- --size 512` lance une petite carte pour des essais rapides.

En build debug, **T** (ou **/**) ouvre une console de commandes : `/tp <x> <z>` (`~` pour une position relative), `/spawn`, `/pos`, `/biome [nom]` (biome actuel, ou aller au plus proche), `/give <objet|all> [quantité]`, `/items`, `/clear`, `/speed [1|10|100]`, `/creative [on|off]`, `/fly`, `/seed`. **↑** rappelle les commandes précédentes, `/help` les liste.

- **Normal** : 50 plaques de fer au départ ; chaque bâtiment se paie en plaques (remboursées au démontage) ; livre minerais et composants au hub pour débloquer convoyeurs, recettes, laminoir, assembleur, broyeur et modules ; chaque machine se construit avec ce que la précédente fabrique. **U** ouvre l'arbre technologique. Fer, cuivre, or, pierre, charbon, pétrole et uranium ont leurs chaînes de production. L'énergie commence avec un brûleur à biomasse (on récolte arbres et buissons au clic gauche), puis une centrale à charbon au bord de l'eau ; le générateur sans combustible est réservé au mode créatif. Le menu de construction (B) est rangé en onglets : Production, Énergie, Logistique (convoyeur, répartiteur, fusionneur, coffre, hub), Modules, Fondations (dalles de 4 m pour construire à plat). Voir [`docs/simulation.md`](docs/simulation.md).
- **Créatif** : tout débloqué, construction gratuite.
- **F5** sauvegarde ; la partie se sauvegarde aussi toutes les 2 minutes, en revenant au menu et en quittant. Détails : [`docs/save-format.md`](docs/save-format.md).
- **Options** (écran titre ou menu pause) : sensibilité de la souris, inversion de l'axe vertical, champ de vision, plein écran, synchronisation verticale, ombres, halo lumineux, anticrénelage (MSAA ×4, FXAA ou aucun), résolution de la vue 3D (50 à 100 %, l'interface reste nette), distance d'affichage des bâtiments, taille de l'interface, fréquence de la sauvegarde automatique. Enregistrées dans `settings.ron`, à côté du dossier des sauvegardes.

## Démo

Une usine complète et automatique, en deux secondes (mode créatif, sans passer par l'écran titre) :

```bash
cargo dev -- --seed 42 --demo
```

La scène pose, près du point d'apparition : extracteur sur le gisement de départ → four → assembleur d'engrenages → hub, reliés par des convoyeurs et alimentés par deux générateurs via un poteau, avec des modules de vitesse et d'efficacité. Pour la voir tourner :

1. Clique pour jouer, puis repère les bâtiments (l'overlay F3 indique le gisement de départ).
2. **T** ouvre la console, puis `/speed 100` accélère le temps : l'objectif en haut à droite avance jusqu'à la notification « 50 plaques de fer livrées ».
3. **E** sur une machine ouvre son panneau : états, débits, modules, réseau.
4. Éloigne-toi à plus de 170 m (**V** pour voler) : l'overlay montre l'affichage déchargé, et la production continue. Reviens : tout réapparaît.
5. **U** ouvre [l’arbre technologique](screenshots/arbre-technologique.png). Suis les liens du haut vers le bas. Clique sur une recherche pour voir ses prérequis, les quantités livrées et les recettes ou machines débloquées. La molette et les flèches déplacent la vue. **H** affiche toutes les commandes.

Build optimisée à partager : `cargo build --release`, puis `./target/release/project-ascension --demo`. Le binaire se suffit à lui-même : police, catalogues et modèles 3D y sont embarqués.
Limites connues : [`docs/known-issues.md`](docs/known-issues.md).

## Commandes

| Commande | Rôle |
|---|---|
| `cargo dev` | Lance le jeu en développement (liaison dynamique de Bevy, recompilation rapide) : écran titre |
| `cargo dev -- --seed 42` | Joue directement sur une seed précise (même seed → même monde), sans sauvegarde sauf F5 |
| `cargo dev -- --seed 42 --name "Mon île"` | Idem, dans un monde nommé qui se sauvegarde |
| `cargo dev -- --load mon-ile` | Reprend directement un monde sauvegardé |
| `cargo dev -- --demo` | Lance le jeu avec la scène de démonstration (créatif) |
| `cargo dev -- --seed 42 --demo --screenshot screenshots/vue.png` | Prend les vues fixes (usine, détail, paysage, carte, menus, puis chaque biome au sol et en l'air) puis quitte (voir [`docs/visual-style.md`](docs/visual-style.md)) |
| `cargo run --release -- --seed 42 --demo --screenshot shots/v.png --bench` | Mêmes vues, tenues 4 fois plus longtemps : FPS moyen et pire frame de chaque vue dans les logs (voir [`docs/known-issues.md`](docs/known-issues.md)) |
| `cargo dev -- --title-screenshot screenshots/titre.png` | Capture l'écran titre puis quitte |
| `cargo test --features dev stress -- --ignored --nocapture` | Test de charge (1 000 bâtiments) |
| `cargo run --release` | Lance une build optimisée (plus longue à compiler) |
| `cargo test` | Tests unitaires (génération, déterminisme, simulation, déplacement) |
| `cargo fmt --check` | Vérifie le formatage |
| `cargo clippy --all-targets -- -D warnings` | Lint, avertissements traités comme des erreurs |

## Contrôles

Les touches sont **physiques** : sur un clavier AZERTY, W/A/S/D correspondent automatiquement à Z/Q/S/D.

| Touche | Action |
|---|---|
| Clic gauche | Capturer la souris et jouer |
| Souris | Regarder autour |
| Z Q S D (AZERTY) / W A S D (QWERTY) | Avancer, gauche, reculer, droite |
| V | Basculer entre marche et vol |
| Espace | Sauter (marche) / monter (vol) |
| Ctrl gauche | Descendre (vol) |
| Maj | Courir (marche) / accélérer ×4 (vol) |
| Échap | Menu pause (reprendre, sauvegarder, options, revenir au menu, quitter), ou fermer le menu ouvert |
| F5 | Sauvegarder |
| Maj + Échap | Quitter |
| Clic gauche (en jeu) | Détruire le rocher visé (surligné, portée 12 m) |
| Tab | Inventaire (glisser-déposer les cases pour les déplacer) |
| M | Carte de l'île : relief, courbes de niveau tous les 20 m, toi et tes bâtiments (molette : zoom, glisser ou flèches : déplacer, F : recentrer ; en debug, clic droit : s'y téléporter ; en créatif, tous les gisements) |
| E (en visant un bâtiment) | Ouvrir son panneau : état, réseau, entrée/sortie, marche/arrêt |
| B | Menu de construction : bâtiment, convoyeur ou module |
| Clic gauche / droit (construction) | Poser / démonter (ou annuler un convoyeur en cours, retirer un module visé) |
| R (construction) | Tourner de 90° |
| Échap (construction) | Arrêter de construire |
| H | Aide : toutes les commandes, légende des voyants |
| G | +50 minerais de fer et de cuivre (outil de test) |
| F3 | Afficher / masquer l'overlay debug |
| F12 | Capture d'écran dans `screenshots/` |
| T ou / | Console de commandes (builds debug) : `/help`, `/tp`, `/give`, `/speed`… |
| I / O | Remplir la machine visée (+10) / vider sa sortie (outil de test) |

## Conventions

- 1 unité = **1 mètre**, axe **Y vers le haut**, repère main droite de Bevy.
- La simulation avance à **pas fixe** (20 Hz, provisoire), indépendamment des FPS, et s'arrête en pause.
- Le temps simulé est compté en **ticks entiers** (`src/simulation/clock.rs`), sans dépendance à Bevy.
- Le monde est centré sur l'origine, la mer est à y = 0. La génération est déterministe : voir [`docs/worldgen.md`](docs/worldgen.md).
- Gisements infinis, débits entiers, placement : voir [`docs/simulation.md`](docs/simulation.md).
- Couleurs par famille de bâtiment et signaux réservés : voir [`docs/visual-style.md`](docs/visual-style.md).

## Organisation

```text
src/
├── main.rs          # assemblage de l'application
├── config.rs        # options de lancement (--seed, --demo, --name, --load, --screenshot, --bench)
├── game.rs          # écrans (titre / en jeu), session, mise en place et nettoyage d'un monde
├── app.rs           # état d'une partie : en jeu / menu / pause, souris, fermeture
├── persistence.rs   # format de sauvegarde RON versionné, écriture atomique (Rust pur)
├── save.rs          # F5, sauvegarde automatique, chargement d'une partie
├── settings.rs      # options du joueur (settings.ron) et leur application
├── render_scale.rs  # vue 3D rendue en résolution réduite puis agrandie (réglage)
├── world/           # bruit, heightmap, rochers, gisements (Rust pur), chunks, mer ; sky.rs : ciel, soleil, exposition
├── player/          # marche (gravité, saut, collisions) et vol
├── interaction.rs   # réticule, visée (terrain, rocher, bâtiment), destruction des rochers
├── building/        # mode construction ; règles de placement en Rust pur
├── collision.rs     # obstacles cercle / rectangle, sans moteur physique
├── inventory.rs     # objets, piles, inventaire, transferts (Rust pur)
├── ui/              # menus : inventaire, panneaux de machine, construction, arbre technologique ; screens.rs : titre, pause, options
├── simulation/      # SimWorld à pas fixe : machines, modules, convoyeurs, réseau, tech.rs : recherches et coûts (Rust pur)
└── debug/           # overlay F3, bandeau de pause, captures (F12, --screenshot)

assets/fonts/        # Fira Sans (licence OFL), police de l'interface embarquée dans le binaire
assets/models/       # modèles Blender exportés (.glb), embarqués dans le binaire
```
