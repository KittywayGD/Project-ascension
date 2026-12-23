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

### Usine vitrine (pour les vidéos)

Une usine propre qui fabrique les **29 objets fabricables d’origine**, du minerai au processeur quantique (sans les recettes ajoutées depuis le catalogue) :

```bash
cargo dev -- --seed 42 --showcase
```

- Une **plateforme de fondations** d'un seul niveau, posée sur le terrain le plus plat près du point d'apparition. Les machines sont alignées en colonnes et le flux va toujours dans le même sens : en haut la mécanique (fer et cuivre broyés, fils, engrenages, moteurs, circuits), en bas la chimie (acier, plastique, batteries, uranium), à droite la fin de chaîne. Trois hubs reçoivent les briques, les moteurs et les processeurs quantiques, et une centrale de 12 générateurs occupe le coin libre. Des modules équipent la fin de chaîne et les broyeurs.
- Un seul croisement de tapis, impossible à éviter (le circuit avancé nourrit à la fois le cœur nucléaire, la cellule et le processeur) : il passe **en pont**, sur un relais posé sur deux dalles empilées.
- Le fer, le cuivre, la pierre et le charbon viennent de gisements proches. L'or, le pétrole et l'uranium n'existent que dans leur biome, toujours à plusieurs centaines de mètres : des **avant-postes** (extracteur, générateur, poteau) les envoient par des lignes de convoyeurs droites, avec un relais au plus tous les 32 m (environ 3,8 km de lignes sur la seed 42). Les premiers objets lointains mettent une dizaine de minutes à arriver : `/speed 100` dans la console.
- `cargo dev -- --seed 42 --showcase=chests` remplace ces trois lignes par des **coffres pleins** au bord de la plateforme (1 800 unités chacun, plusieurs heures d'autonomie). La production démarre tout de suite.

On apparaît en vol, face à l'usine. Le placement passe par les mêmes règles que le joueur. Les rochers sous la plateforme et les plantes sous les bâtiments et les tapis sont retirés. Ça marche aussi sur d'autres seeds (site, gisements et lignes sont cherchés automatiquement), mais le plan a été vérifié sur la 42. Le test `cargo test --release showcase -- --ignored` construit les deux variantes et vérifie que les 29 objets passent sur les tapis.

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
| `cargo dev -- --seed 42 --showcase` | Usine vitrine qui fabrique tous les objets ; `--showcase=chests` pour des coffres au lieu des lignes longue distance |
| `cargo dev -- --seed 42 --demo --screenshot screenshots/vue.png` | Prend les vues fixes (usine, détail, paysage, carte, menus, puis chaque biome au sol et en l'air) puis quitte (voir [`docs/visual-style.md`](docs/visual-style.md)) |
| `cargo run --release -- --seed 42 --demo --screenshot shots/v.png --bench` | Mêmes vues, tenues 4 fois plus longtemps : FPS moyen et pire frame de chaque vue dans les logs (voir [`docs/known-issues.md`](docs/known-issues.md)) |
| `cargo dev -- --seed 42 --demo --window 1280x720 --screenshot shots/v.png --views machine,construction` | Fenêtre de la taille donnée (vérifier l'interface en fenêtré) et seulement les vues nommées (`machine`, `inventaire`, `construction`, `options`, `pause`…) |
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
| L | Allumer / éteindre la lampe frontale |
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
| A (AZERTY) / Q (QWERTY), ou clic molette | Pipette : reprendre le bâtiment visé (orientation et recette comprises), le tapis, la conduite ou le module |
| Ctrl+Z (⌘Z sur Mac) | Annuler la dernière pose, remboursée (20 poses mémorisées, pas sauvegardées) |
| Maj + clic (inventaire) | Envoyer la pile de l'autre côté : inventaire ↔ coffre ou machine ouverte |
| Glisser au clic droit (inventaire) | Ne déplacer que la moitié de la pile |
| Échap (construction) | Arrêter de construire |
| H | Aide : toutes les commandes, légende des voyants |
| G | +50 minerais de fer et de cuivre (outil de test) |
| F3 | Afficher / masquer l'overlay debug |
| F12 | Capture d'écran dans `screenshots/` |
| T ou / | Console de commandes (builds debug) : `/help`, `/tp`, `/give`, `/speed`… |
| I / O | Remplir la machine visée (+10) / vider sa sortie (outil de test) |

## Son

Aucun enregistrement extérieur : `art/sounds/make_sounds.py` fabrique tous les sons par synthèse (numpy, puis ffmpeg en Ogg Vorbis) dans `assets/sounds/`, embarqués dans l'exécutable (`src/sound.rs`).

- **Ambiance en boucle** : vent (plus fort en hauteur), vagues (selon la mer à moins de 60 m), oiseaux le jour, grillons la nuit, bourdonnement de l'usine (machines actives à moins de 40 m). Les volumes glissent en une seconde environ ; en pause, l'usine se tait.
- **Sons ponctuels** : pose, démontage, refus, clic de bouton, recherche débloquée, récolte, rocher.
- **Options → Son** : volume général, ambiance, effets. Les captures (`--screenshot`) sont muettes.
- Régénérer : `python3 art/sounds/make_sounds.py` (ou seulement certains : `… wind waves`).

## Conventions

- 1 unité = **1 mètre**, axe **Y vers le haut**, repère main droite de Bevy.
- La simulation avance à **pas fixe** (20 Hz, provisoire), indépendamment des FPS, et s'arrête en pause.
- Le temps simulé est compté en **ticks entiers** (`src/simulation/clock.rs`), sans dépendance à Bevy.
- Le monde est centré sur l'origine, la mer est à y = 0. La génération est déterministe : voir [`docs/worldgen.md`](docs/worldgen.md).
- Gisements infinis, débits entiers, placement : voir [`docs/simulation.md`](docs/simulation.md).
- Couleurs par famille de bâtiment et signaux réservés : voir [`docs/visual-style.md`](docs/visual-style.md).

## Catalogue

Les objets, recettes, bâtiments, recherches, chapitres et routes sont décrits dans [`assets/data/recipes.json`](../assets/data/recipes.json) et [`assets/data/technologies.json`](../assets/data/technologies.json). Le jeu les charge **au lancement**, avant l'écran titre :

- Lancé par `cargo`, il lit les fichiers du projet : une quantité ou une durée modifiée prend effet au prochain lancement, sans recompiler. Un binaire copié ailleurs lit `assets/data/` à côté de lui s'il existe, sinon la copie embarquée.
- Un catalogue invalide **empêche le lancement** et la liste des problèmes s'affiche dans le terminal, avec le fichier et l'identifiant en cause (`recipes.json · recette Wire : objet « CopperPlat » inconnu`). Les clés inconnues sont refusées avec leur ligne.
- Contrôles : références entre fichiers, doublons, quantités et durées non nulles, prises des machines (tapis, conduites, gabarit), objets fabricables, cycle de prérequis, chaque plan accordé par une seule recherche et chaque recette ou bâtiment par au moins une, ouverture des chapitres par la route du chapitre précédent, équipements et rendements des routes recalculés, étapes du Stargate.
- `cargo test catalog` vérifie les fichiers livrés.

Ce que le jeu en tire (`src/catalog/game.rs`) :

- **Objets** : tous ceux qui voyagent sur tapis. Les fluides en conduite ne sont pas encore en jeu.
- **Recettes** de toutes celles du four, de l’assembleur, du broyeur et du laminoir qui n’emploient que ces objets. Une recette ajoutée au JSON pour l’une de ces machines apparaît au lancement suivant, sans toucher au code. Il lui faut, comme à toutes, une recherche qui l’accorde.
- Toutes ne sont pas encore réalisables : certaines attendent un ingrédient d’un atelier à venir. Un objet qu’aucune chaîne en jeu ne produit reste annoncé « pas encore en jeu » dans l’arbre.
- **Coûts** de construction, **puissances** des machines et des générateurs, combustible, débit de l'extracteur, **kit de départ**.
- **Arbre de recherche** complet (U) : 49 recherches en 5 chapitres, parents, livraisons au hub, plans accordés. Les plans que le code ne sait pas encore faire (nouveaux ateliers, routes, plateforme, Stargate) sont marqués « à venir » ; les recherches qui demandent un objet pas encore en jeu ou un retour de fusée restent verrouillées.
- **Les identifiants du catalogue font partie du format de sauvegarde** : renommer ou supprimer un objet ou une recette casse les parties qui l’emploient.
- Le code nomme encore quelques objets et recettes (`ItemKind::IronPlate`, `CraftRecipe::Gear`) et les bâtiments (`BuildingKind`). Au lancement, le jeu vérifie que chacun existe dans le catalogue, sous le même nom.

Restent en Rust : le générateur créatif, le prix du convoyeur au mètre, les modules (coûts, effets), l'énergie des combustibles, les noms accordés, abréviations et couleurs des 38 objets d’origine. Les autres s’affichent sous la forme « 3 × nom », avec une abréviation et une couleur générées.

## Organisation

```text
src/
├── main.rs          # assemblage de l'application ; charge le catalogue avant tout monde
├── catalog/         # catalogues JSON : lecture stricte, résolution des identifiants, contrôles (Rust pur)
├── config.rs        # options de lancement (--seed, --demo, --showcase, --name, --load, --screenshot, --bench, --window, --views)
├── scene.rs         # scène de démonstration (--demo)
├── showcase.rs      # usine vitrine (--showcase) : site, plateforme, plan, poteaux, lignes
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

assets/data/         # recipes.json et technologies.json, lus au lancement (voir « Catalogue »)
assets/fonts/        # Fira Sans (licence OFL), police de l'interface embarquée dans le binaire
assets/models/       # modèles Blender exportés (.glb), embarqués dans le binaire
```
