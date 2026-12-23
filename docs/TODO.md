# Project Ascension — TODO.md

> **Projet :** sandbox industriel 3D en **Rust**, centré sur l'exploration, la construction et l'automatisation.
>
> **Statut actuel.** V0.1 jouable. Les catalogues des cinq chapitres sont rédigés. Leur intégration en jeu est [planifiée dans le backlog](#progression-de-lîle-au-stargate).
> **Approche :** développer une **vertical slice** jouable, puis élargir progressivement.  
> **V0 :** build de test personnel — pas de sauvegarde, pas de progression.  
> **V0.1 :** arbre de technologies primitif + sauvegardes.  
> **Légende :** `[ ]` à faire · `[x]` fait · `⭐` indispensable à la V0 · `↗` évolution ultérieure · `⚠️` risque à surveiller.

---

## 0. Vision et règles du projet

### Identité du jeu

> Principes directeurs, pas des tâches : à relire à chaque jalon.

- Description en une phrase : *« Un sandbox industriel 3D sur une carte naturelle procédurale, où l'on assemble des machines modulaires pour exploiter et automatiser des ressources infinies. »*
- Privilégier l'**ingénierie et l'automatisation** plutôt que la survie ou le farm manuel.
- Carte **finie**, **aléatoire**, **reproductible à partir d'une seed**.
- **Terrain lisse** (maillage 3D / heightmap), **pas** un univers de cubes destructibles.
- Terrain principal **non destructible** ; seuls certains rochers/obstacles sont des objets destructibles distincts.
- **Gisements inépuisables** dont le **débit** d'extraction est limité.
- **Machines fixes** avec **noyau + modules physiques connectables**.
- Les usines continuent à tourner **hors du champ de vision** du joueur.
- Pas de progression technologique en V0 ; un arbre primitif arrive en V0.1.
- Construction précise et agréable (accrochage / placement / rotation).

### Hors périmètre de la V0

- [x] **↗** Arbre de technologies, paliers et recherche — version primitive livrée en V0.1.
- [x] **↗** Sauvegarde / chargement — livré en V0.1.
- [x] **↗** Écran titre et menus — livrés en V0.1 (les options de lancement le sautent toujours).
- [ ] **↗** Trains, rails, signaux et gares.
- [ ] **↗** Drones et stations logistiques.
- [ ] **↗** Véhicules libres, machines roulantes et physique façon Besiege.
- [ ] **↗** Terrain entièrement déformable, minage voxel et tunnels creusés à volonté.
- [ ] **↗** Multijoueur, serveurs dédiés et synchronisation réseau.
- [ ] **↗** Fluides complexes, chimie et réseaux haute pression.
- [ ] **↗** Faune, combats, santé/faim et survie.
- [ ] **↗** Système de mods public, scripting joueur et marketplace.
- [ ] **↗** Carte immense ultra-détaillée avant d'avoir une boucle de gameplay fonctionnelle.

### Définition du succès

**Vertical slice V0 :** lancer le jeu, créer un monde avec une seed, se déplacer sur un terrain naturel, trouver un gisement, poser un extracteur, connecter une alimentation et une machine, transférer une ressource, ajouter/retirer un module visible, observer la production. La V0 est un **build de test personnel** : pas de sauvegarde ni de progression (voir V0.1).

- [ ] **⭐** La vertical slice fonctionne **sans intervention dans le code pendant la partie**.
- [ ] **⭐** La seed reproduit les mêmes caractéristiques du monde avec les mêmes paramètres/version de génération.
- [ ] **⭐** Une usine éloignée continue de produire au rythme prévu.
- [ ] **⭐** Les outils de test (accélération du temps, items et pose gratuits) permettent de vérifier un débit en quelques secondes.
- [ ] **⭐** Les erreurs ordinaires (manque d'énergie, sortie pleine, module invalide) ne font pas planter le jeu.

---

## 1. Décisions techniques à verrouiller

> Ne pas décider tout immédiatement. Écrire une courte décision dans `docs/decisions/` pour chaque choix structurant.

- [ ] **⭐** Valider **Bevy** comme moteur (ECS, rendu, entrée, scènes, UI initiale).
- [ ] **⭐** Vérifier la **compatibilité des versions** Rust/Bevy/physique avant de fixer `Cargo.toml` et `Cargo.lock`.
- [ ] **⭐** Choisir l'outil de physique **uniquement** pour les collisions utiles (joueur, sol, objets), sans surdimensionner — envisager **aucun moteur physique** en V0 (hauteur du sol lue sur la heightmap, raycast maison).
- [x] **⭐** Choisir un générateur de bruit déterministe pour les reliefs (Perlin maison, sans libm).
- [ ] **⭐** Définir **unités et conventions** : mètres, secondes, puissance et énergie, coordonnées et axes (fait pour mètres, axes et ticks ; puissance/énergie en M3).
- [x] **⭐** Définir un **tick de simulation fixe** indépendant de la fréquence d'affichage (20 Hz provisoire).
- [ ] **⭐** Décider si la V0 reste dans **un seul crate** organisé en modules (recommandé au départ).
- [ ] **⭐** Définir des identifiants stables pour la simulation : ne jamais utiliser les `Entity` Bevy comme clés (indispensable même sans sauvegarde, prépare la V0.1).
- [ ] **⭐** Garder la simulation dans une **struct Rust pure** (`SimWorld`) indépendante de Bevy ; Bevy lit cet état et affiche les meshes.
- [ ] **⭐** Utiliser des **entiers** dans la simulation (progression en ticks, énergie en `u64`, items en `u32`) pour éviter la dérive flottante.
- [x] **↗** Décrire la production et la progression des cinq chapitres dans deux catalogues JSON de schéma v1. [Recettes et bâtiments](assets/data/recipes.json) · [Technologies et déblocages](assets/data/technologies.json)
- [x] **↗** Charger ces catalogues au lancement pour qu’une modification de quantité, de durée ou de prérequis prenne effet au prochain démarrage (lus sur le disque, copie embarquée en secours). [Travaux d’intégration](#charger-et-valider-les-catalogues)
- [ ] **↗** Étendre les données configurables aux coûts et aux effets des modules de machine. Leurs conditions de déblocage figurent déjà dans l’arbre technologique.
- [ ] **⭐** Épingler la version de Bevy et ne monter de version qu'entre deux jalons.
- [x] **⭐** ~~Épingler la crate de bruit~~ Bruit maison figé avec le projet ; tout changement de relief incrémente `WorldGenVersion`.
- [x] **↗** Choisir un format de sauvegarde versionné (V0.1) : RON via serde, `SAVE_VERSION`.
- [ ] **⭐** Prévoir des paramètres de génération regroupés dans une structure versionnée.
- [ ] Documenter les décisions dans `docs/decisions/0001-architecture.md`.
- [ ] Écrire un mini glossaire : node, gisement, core, module, socket, réseau, tick, chunk, secteur, seed.

### Organisation du dépôt proposée

```text
project-ascension/
├── Cargo.toml
├── Cargo.lock
├── README.md
├── TODO.md
├── assets/
│   ├── data/          # recipes.json et technologies.json
│   ├── materials/
│   ├── meshes/
│   ├── shaders/
│   └── ui/
├── docs/
│   ├── architecture.md
│   ├── save-format.md
│   ├── worldgen.md
│   └── decisions/
├── tests/
│   └── fixtures/
└── src/
    ├── main.rs
    ├── app.rs
    ├── config.rs
    ├── player/
    ├── world/
    │   ├── generation.rs
    │   ├── terrain.rs
    │   ├── chunks.rs
    │   └── resources.rs
    ├── building/
    ├── machines/
    │   ├── core.rs
    │   ├── modules.rs
    │   └── recipes.rs
    ├── simulation/
    │   ├── clock.rs
    │   ├── energy.rs
    │   ├── logistics.rs
    │   └── production.rs
    ├── persistence/   # V0.1
    ├── ui/
    └── debug/
```

> Le découpage est **indicatif**. Ne pas créer 20 crates ni une architecture de plugins compliquée avant d'en avoir besoin.

---

## 2. Jalons — ordre recommandé

| Jalon | Livrable visible | Critère de passage |
|---|---|---|
| **M0 — Boot** | Fenêtre 3D + contrôles | Lancement reproductible et propre |
| **M1 — Terrain** | Carte lisse procédurale | Seed stable, collision, déplacement |
| **M2 — Ressources** | Gisement + extracteur + placement | Extracteur posé en jeu, extraction périodique mesurable |
| **M3 — Industrie** | Générateur + consommateur | Production bloquée sans énergie |
| **M4 — Modules** | Noyau + modules visibles | Ajout/retrait modifie la simulation |
| **M5 — Logistique** | Transfert entre machines | Petite chaîne entièrement automatique |
| **M6 — Hors champ** | Simulation sans rendu | Usine éloignée produit au rythme prévu |
| **M7 — V0 jouable** | UX minimale, tests | Boucle complète jouable en test perso |
| **V0.1** | Arbre techno primitif + sauvegardes | Palier débloqué par livraisons ; partie identique après redémarrage |
| **Île → Aster → Nivéa → Iris → Umbra** | 49 technologies, 347 recettes et 42 bâtiments jusqu’au Stargate | Une partie normale atteint l’ouverture de la porte avec les ressources accessibles à chaque chapitre. [Plan d’implémentation](#progression-de-lîle-au-stargate) |

> **Règle de progression :** ne pas lancer M(n+1) si le critère principal de M(n) n'est pas vérifié. On peut garder des petites expérimentations en parallèle, pas restructurer sans fin.

---

## M0 — Initialisation du projet ⭐

### Environnement

- [x] Installer/vérifier `rustup`, `cargo`, `rustfmt`, `clippy` (Rust 1.100.0).
- [x] Créer le dépôt Git et le projet Cargo.
- [x] Ajouter `.gitignore` adapté à Rust, IDE, caches et builds.
- [x] Définir une version minimale de Rust cohérente avec les dépendances retenues (`rust-version = "1.97.1"`, imposée par Bevy 0.20).
- [x] Ajouter Bevy (0.20.1) et démarrer une fenêtre 3D.
- [x] Réduire les temps de compilation : `[profile.dev] opt-level = 1`, `[profile.dev.package."*"] opt-level = 3`, feature `bevy/dynamic_linking` en dev (alias `cargo dev`).
- [x] Afficher un sol, un cube et une lumière.
- [x] Mettre en place une **caméra libre (vol)** en premier.
- [ ] **↗** Ajouter plus tard la marche FPS (gravité, hauteur du sol), avec un raccourci de bascule vol/marche.
- [x] Ajouter pause, reprise et fermeture propre (Échap, Maj+Échap, pause auto à la perte de focus).
- [x] Ajouter un overlay debug : FPS, position, état et temps simulé (F3).
- [x] Configurer un niveau de logs lisible (`info`, `warn`, `error`).
- [x] Définir un style de code et activer formatage/lint (rustfmt par défaut, clippy `-D warnings`).
- [x] Rédiger `README.md` avec installation, lancement et commandes.
- [x] Ajouter une CI : `cargo fmt --check`, `cargo clippy`, `cargo test` (`.github/workflows/ci.yml`, **pas encore exécutée** : aucun remote).

**Validation M0**

- [ ] Le jeu démarre depuis une installation propre suivant le README.
- [ ] La caméra libre se déplace et regarde autour sans à-coups.
- [ ] Aucune erreur au démarrage ; les checks CI passent.

---

## M1 — Monde fini, lisse et procédural ⭐

### Prototype du relief

- [x] Choisir une taille **très petite pour commencer** (512 × 512 m, 1 m par cellule).
- [x] Créer `WorldSeed`, `WorldGenConfig` et `WorldGenVersion`.
- [x] Écrire un générateur de hauteur **déterministe** (mêmes entrées → même sortie) : Perlin maison, voir `docs/worldgen.md`.
- [x] Générer un maillage de terrain à partir d'une heightmap.
- [x] Calculer normales et UV pour un rendu correct.
- [x] Ajouter une collision du terrain cohérente avec son maillage (`height_at` interpole sur les triangles affichés).
- [x] Ajouter eau/mer simplifiée pour visualiser les zones basses.
- [x] Ajouter une ou deux matières de sol dépendant de l'altitude ou de la pente (couleurs de sommets : fond marin, sable, herbe, roche).
- [x] Définir une frontière explicite du monde : bande côtière qui plonge sous la mer, eau profonde infranchissable à pied, bords de carte bloquants.
- [x] Afficher seed, dimensions et position dans le debug overlay.
- [x] Mode marche avec gravité et saut, bascule marche/vol (V), sans moteur physique.
- [x] Seed en argument : `cargo dev -- --seed 42` (aléatoire sinon, affichée dans l'overlay).
- [x] Vitesse réelle du joueur dans l'overlay (totale, horizontale, verticale).

### Terrain par secteurs / chunks

- [x] Découper le terrain en secteurs stables, indépendants de la caméra (chunks de 64 × 64 m).
- [x] Éviter les fissures visibles aux frontières des secteurs (heightmap et normales globales, test dédié).
- [x] Générer/préparer les maillages sans bloquer excessivement la frame principale (génération 8 ms + maillage 17 ms au démarrage).
- [ ] Afficher/masquer les secteurs selon la distance de vue (terrain : inutile à 512 m, tout reste affiché ; bâtiments : fait en M6).
- [ ] Libérer les ressources graphiques des secteurs non visibles (idem : bâtiments déchargés au-delà de 170 m).
- [x] **Ne pas supprimer les données de simulation** quand un secteur est masqué.
- [ ] Ajouter LOD **uniquement lorsque les mesures montrent qu'il est nécessaire**.

### Génération à plus grande échelle ↗ (après M5 / post-V0)

- [x] Séparer la génération en phases : forme générale, climat, biomes, relief, rochers, ressources, végétation.
- [x] Préparer masques de température, humidité et pente (`ClimateMap`).
- [x] **5 biomes** dans les nouveaux mondes : prairie, forêt, badlands, marais, montagnes (relief, sol, herbe, plantes, rochers, ressources). [Biomes](docs/worldgen.md#biomes-v5)
- [x] Éviter les transitions absurdes entre régions (fondu de ~250 m, végétations mélangées).
- [x] Définir des points de départ valides et accessibles (centre de l'île, toujours en prairie émergée).
- [x] Minerais de `recipes.json` répartis par biome : quartz, calcaire, argile, bauxite, cassitérite, sel gemme, graphite, magnésite (extractibles ; leurs recettes viendront avec les chapitres).
- [ ] Autres sources de l'île : eau douce, air, gaz hélié (machines dédiées). Biome volcanique.
- [x] Ambiance chaleureuse des biomes : lumière et brume par biome, feuillages, petit décor au sol, particules. [Style visuel](docs/visual-style.md#rendu)
- [ ] Effets des biomes sur le joueur ou les machines, météo : à décider.
- [x] ~~Tester une carte intermédiaire de 4 × 4 km~~ Passé directement à la cible.
- [x] **Île de 8 × 8 km** pour les nouveaux mondes (relief continental, côte circulaire, ~27 km² de terres). Terrain en quadtree de tuiles à niveaux de détail, décor affiché autour du joueur, index spatial pour collisions, visée et génération. Les anciennes parties gardent leur carte de 512 m. [Génération du monde](docs/worldgen.md#tailles-de-carte)
- [x] Revoir la couleur des basses plaines (0 à 3 m), peintes en sable sur de grandes surfaces (mondes à biomes).
- [ ] Afficher un décor simplifié (forêts lointaines) au-delà du rayon du décor, visible depuis les hauteurs.
- [x] **Herbe** : touffes low-poly autour du joueur (~70 m), un maillage par case de 16 m, rien sur la plage, la roche, les bâtiments, les rochers ni les gisements. [Herbe](docs/worldgen.md#herbe-visuelle)
- [ ] Atténuer la limite de l'herbe (~70 m), visible sur les collines en face : densité décroissante avec la distance ou herbe plus éparse au loin.
- [ ] Vérifier que l'ensemble est agréable à parcourir, pas seulement vaste.

### Rochers destructibles (sans terrain déformable)

- [x] Modéliser les rochers destructibles comme **objets distincts** du terrain (`world/rocks.rs`, placement déterministe, ID stables).
- [x] Ajouter état intact/détruit et collision associée (repoussé par les hauts, enjambe les bas, glisse dessus en vol).
- [x] Ajouter une interaction simple de destruction : réticule, rocher visé surligné à 8 m, clic gauche.
- [ ] **↗** Persister leur destruction dans la sauvegarde (V0.1).
- [x] S'assurer que détruire un rocher ne déclenche **aucune reconstruction du terrain** (test : empreinte du terrain inchangée).

**Validation M1**

- [x] Une seed et une config identiques produisent le même relief (test `reference_seed_checksum`, empreinte identique jeu/tests).
- [ ] Le joueur marche sur un terrain naturel sans trous visibles entre secteurs.
- [ ] Les limites de la carte sont gérées proprement.
- [x] Un rocher destructible peut disparaître sans modifier la géométrie du sol.

---

## M2 — Gisements infinis et extraction ⭐

### Modèle de ressource

- [x] Définir `ResourceKind` : **fer** (obligatoire) et cuivre (facultatif).
- [x] Définir `Deposit` : type, position, pureté, rayon (le point d'attache est le centre).
- [x] Documenter la règle : **réserve infinie, débit limité**, sans décrément de stock du gisement (`docs/simulation.md`).
- [x] Définir une unité de débit (unités/minute, accumulateur entier par tick : `⌊n × r / 1200⌋`).
- [x] Définir la relation entre pureté, extracteur et production (impur 15, normal 30, pur 60 /min).
- [x] Rendre gisements facilement identifiables en jeu (amas de pépites colorées, plus nombreuses si pur).
- [x] Ajouter affichage des caractéristiques d'un gisement ciblé (overlay F3 + bandeau construction).

### Placement procédural des ressources

- [x] Générer les positions à partir de la seed, indépendamment de l'ordre de chargement des secteurs (génération globale, `WORLDGEN_VERSION` 2).
- [x] Éviter les gisements hors carte, dans l'eau ou sur des pentes inaccessibles (emprise 3 × 3 m plate à 60 cm près).
- [x] Définir des distances minimales entre gisements selon leur type (70 m même type, 30 m tous types).
- [x] **↗** Répartir les gisements par biomes : or, pétrole et uranium exclusifs (nouveaux mondes).
- [x] Prévoir un quota minimal **par type de ressource nécessaire au gameplay** (`ResourceKind::MANDATORY`).
- [x] Prévoir un **contrôle après génération** : toute ressource obligatoire est présente (`check_quotas`, testé sur 24 seeds).
- [x] Prévoir une correction déterministe ou une régénération ciblée si un quota échoue (fer de départ créé en spirale autour du spawn).
- [x] Vérifier l'accessibilité d'au moins un gisement de démarrage depuis le spawn (≤ 64 m, à pied sans eau profonde).
- [x] Ne pas introduire trop tôt de minerais rares ou de progression technologique.

### Placement minimal (avancé depuis M4)

- [x] Créer un mode construction (B) avec **fantôme** d'objet avant la pose.
- [x] Ajouter un raycast de sélection sur le terrain et un aperçu valide/invalide (vert/rouge + motif du refus).
- [x] Permettre la rotation par pas de 90° (R).
- [x] Trancher la règle de placement sur terrain irrégulier : **grille de 1 m + fondation automatique** ; un extracteur s'aligne sur le centre du gisement.
- [x] Pose gratuite en V0 (mode créatif). Démontage au clic droit.

### Outils de test

- [x] Accélération du temps : ×1, ×10, ×100 (T ; N ticks de simulation par tick fixe).
- [x] Apparition d'items à la demande dans un inventaire ciblé (I : +10, O : vider).
- [x] Overlay debug des flux et de l'état des machines (machine visée + résumé global ; réseaux électriques en M3).

### Extracteur simple

- [x] Créer un extracteur qui s'aligne sur le gisement.
- [x] Empêcher le placement si aucun gisement compatible n'est ciblé.
- [x] Autoriser l'extraction uniquement quand les conditions de fonctionnement sont remplies (gisement + place en sortie ; énergie en M3).
- [x] Mettre les ressources extraites dans un **inventaire de sortie** borné (50).
- [x] Suspendre la production lorsque la sortie est pleine (progression conservée).
- [x] Afficher le débit réel et l'état (`actif`, `bloqué` ; `sans énergie` en M3), voyant vert/orange sur la machine.
- [x] Créer des tests unitaires pour le calcul de production.

### Inventaire et panneau de machine (demandé en test)

- [x] Inventaire du joueur : 27 cases, piles de 100 (`src/inventory.rs`, Rust pur), ouvert avec Tab.
- [x] Panneau d'extracteur (E en le visant) : état, débits, avancement vers la prochaine unité, sortie, bouton « Tout prendre ».
- [x] Transfert sortie → inventaire **sans perte ni duplication** (ce qui ne rentre pas reste dans la machine ; testé).
- [x] Menu ouvert : souris libre, joueur immobile, **simulation qui continue**.
- [x] Types d'objets (`ItemKind`) séparés des ressources de gisement : l'extracteur produit du **minerai**.
- [x] Aide contextuelle sous le réticule (E : ouvrir, clic : détruire…).

**Validation M2**

- [ ] L'extracteur se pose via le mode construction (fantôme + rotation), sans commande debug.
- [ ] Un extracteur sur un gisement produit à un débit connu pendant plusieurs minutes (vérifiable en accéléré).
- [x] Le gisement ne s'épuise pas (test : 10 h simulées).
- [x] Le débit ne dépend ni des FPS ni de la distance à la caméra (simulation en ticks, indépendante du rendu ; test dédié).
- [x] Toutes les ressources **actuellement déclarées obligatoires** sont présentes sur une nouvelle carte (test sur 24 seeds).

---

## M3 — Simulation industrielle et réseau d'énergie ⭐

### Horloge et état

- [x] Définir un pas de simulation fixe (20 Hz, à mesurer plus tard ; indépendant du rendu).
- [x] Séparer **données de jeu persistantes** (`SimWorld`, `PlacedBuildings`, inventaire) et **entités/meshes de présentation**.
- [x] Définir `MachineState` : actif, en attente de minerai, sortie pleine, sans énergie, éteint.
- [x] Mettre les calculs de production et consommation dans des systèmes testables sans fenêtre 3D (`simulation/`, 97 tests).
- [x] Accumuler les fractions de production en **entiers** (ticks × millièmes d'alimentation).
- [x] Éviter que la simulation dépende de l'ordre d'itération non déterministe des entités (`BTreeMap` par `BuildingId`).
- [x] Prévoir explicitement la politique de simulation quand le jeu est en pause (pause = figé ; menu ouvert = continue).

### Électricité : modèle initial volontairement simple

- [x] Définir des unités cohérentes de puissance, énergie et durée : watts (`_w`), joules (`_j`), ticks.
- [x] Créer un générateur produisant une quantité fixe de puissance (100 kW, sans carburant en V0).
- [x] Créer un consommateur avec demande énergétique (extracteur 30 kW, four 50 kW).
- [ ] **↗** Créer un stockage/buffer facultatif minimal si nécessaire à la démonstration (pas nécessaire pour l'instant).
- [x] Créer des connexions visibles simples : **poteaux à rayon de connexion automatique** (10 m) et câbles droits.
- [x] Construire les réseaux à partir des connexions effectives (graphe, union-find, `simulation/energy.rs`).
- [x] Recalculer le réseau uniquement après pose/retrait (jamais à chaque tick).
- [x] Définir la règle si la puissance disponible est insuffisante : **satisfaction proportionnelle** (millièmes, arrondi inférieur), documentée.
- [x] Bloquer la consommation si la machine est éteinte, non reliée, bloquée ou sans minerai.
- [x] Afficher puissance produite, demandée et disponible pour le réseau (panneau de machine + overlay F3).
- [x] Écrire des tests : réseau isolé, câble coupé, surcharge, reconnexion, boucle, générateur éteint.

### Première machine consommatrice

- [x] Créer une machine de transformation : le **four**.
- [x] Définir au moins **une recette** entrée → sortie avec durée et coût énergétique (minerai → plaque, 2 s, 100 kJ ; fer et cuivre).
- [x] Afficher le progrès et la raison d'un éventuel arrêt (barre d'avancement, état, gueule rougeoyante, voyant).
- [x] Empêcher l'usage de ressources inexistantes, les productions négatives ou les doubles consommations (consommation unique à la fin de la recette, testée).

**Validation M3**

- [x] Générateur → câble → machine : la recette progresse (testé ; à valider en jeu).
- [x] Retirer le câble ou couper le générateur : la machine s'arrête correctement (testé).
- [x] Remettre l'énergie : la machine reprend selon la règle définie (progression conservée, testé).
- [x] Le résultat est identique sur des durées simulées équivalentes, quels que soient les FPS (testé).

---

## M4 — Machines modulaires façon Oritech ⭐

### Concepts

- [x] Définir un **noyau** de machine : extracteur et four (identité, inventaires, recette, énergie, états, `MachineStats`).
- [x] Définir les **modules comme des objets du monde**, attachés physiquement à un noyau (visibles sur le toit).
- [x] Définir des points d'attache (`Socket`) : 2 emplacements sur le toit de chaque noyau.
- [x] Définir une règle lisible de **rattachement** : noyau compatible, un module par emplacement, emplacement libre le plus proche du point visé.
- [x] Définir des limites explicites : 2 modules par noyau, jamais de module sur un module (aucun cycle), consommation ≥ 20 %.
- [x] Choisir comment représenter et stocker les modules : `SimWorld.modules` (id stable, hôte, emplacement), stats recalculées à chaque changement.
- [x] Séparer **effet de simulation** (`simulation/modules.rs`) et **modèle visuel** (`building/mod.rs`).
- [x] Ne pas coder des exceptions spécifiques à chaque type de machine : bonus additifs génériques appliqués à toute machine.

### Deux modules de démonstration

- [x] Ajouter un module **vitesse** : +50 % de vitesse, +60 % de consommation.
- [x] Ajouter un module **efficacité** : −30 % de consommation (à équilibrer plus tard).
- [x] Recalculer les statistiques à l'ajout ou retrait d'un module (immédiat, testé).
- [x] Autoriser le retrait sans perdre ni dupliquer le contenu de la machine (testé).
- [x] Afficher clairement les stats résultantes dans l'interface (panneau de machine : modules, vitesse, consommation, kW ; débit nominal / théorique / réel).
- [x] Ajouter effets visuels discrets sur les modules actifs/inactifs (pastille lumineuse quand la machine travaille).
- [x] Prévoir le traitement des modules incompatibles (pose refusée avec motif) ou détachés (retirés avec leur machine, aucun module fantôme).

### Placement avancé (le placement de base est en M2)

- [x] Ajouter snap selon le type d'objet : grille de 1 m, centre du gisement (extracteur), emplacements de toit (modules), ports (convoyeurs).
- [x] Vérifier les collisions et empêcher les chevauchements non autorisés (bâtiments, rochers, joueur, gisements).
- [x] Ajouter suppression/démontage propre des objets construits (bâtiments, convoyeurs, modules ; cascade sans fantôme).
- [x] Prévoir des fondations simples pour construire au-dessus du sol irrégulier (fondation automatique, 2,5 m max).
- [x] Confirmer la gratuité de la construction en V0 (mode créatif) ; coûts éventuels avec l'arbre techno en V0.1.

**Validation M4**

- [x] Le module est visible **dans le monde**, pas seulement une case dans l'UI.
- [x] Le même noyau accepte au moins deux types de modules (vitesse et efficacité, combinables).
- [x] Les stats et la production changent immédiatement et correctement (testé : 30 → 45 /min, 30 → 48 kW).
- [x] Placement invalide refusé ; retrait propre ; aucun module fantôme (testé).

---

## M5 — Logistique minimale ⭐

> **Avancé pendant M3 à la demande** : convoyeurs point à point, coffre, glisser-déposer et menu de construction.
> Hub et objectifs ajoutés avec M6.

> **Objectif :** une chaîne fonctionnelle. Les convoyeurs animés complets sont facultatifs au début : un transfert par ports connectés suffit pour valider la simulation.

### Inventaires et ports

- [x] Définir `ItemStack`, inventaire à capacité bornée et type d'item (`src/inventory.rs`).
- [x] Définir ports d'entrée/sortie et compatibilités (sortie jaune, entrée bleue ; extracteur → sortie, four et coffre → entrée + sortie).
- [x] Ajouter transfert d'items entre deux bâtiments connectés : **convoyeurs point à point** (60/min, 1,5 m/s, 40 m max).
- [x] Définir les cas `entrée pleine`, `sortie pleine`, `mauvais item`, `pas de connexion` (le tapis s'accumule puis s'arrête de prendre).
- [x] Garantir la **conservation des objets** (ni duplication ni perte accidentelle ; test de chaîne complète).
- [x] Écrire des tests de transfert, notamment sur les limites de capacité.

### Visualisation / ergonomie

- [x] Ajouter un élément visuel de lien logistique (tapis droit entre les ports).
- [x] Afficher les flux et le contenu des buffers dans l'overlay debug (convoyeur visé, objets en route).
- [x] Ajouter retour visuel quand un item est transféré (cubes colorés qui défilent sur le tapis).
- [x] Éviter de créer une entité physique **par item** (pool de cubes recyclés, purement visuels).
- [x] **Glisser-déposer** dans les inventaires (déplacer, compléter, échanger ; inventaire ↔ coffre ↔ four).
- [x] **Menu de construction** (B) à la place des touches 1–4 ; Échap quitte la construction.

### Chaîne de démonstration

- [x] Construire **gisement → extracteur → four → coffre** (test headless de 5 min simulées).
- [x] Alimenter extracteur et four depuis un générateur.
- [x] Permettre d'accélérer le four par un module de vitesse.
- [x] Ajouter un **hub** qui compte les items livrés, avec 5 objectifs successifs (suivi en haut à droite, notification).
- [x] Tester la saturation du stockage et la reprise après libération de place (tests de convoyeur bloqué).

**Validation M5**

- [ ] La chaîne produit automatiquement sans action du joueur après installation.
- [ ] Les objets sont conservés et les saturations gérées correctement.
- [ ] Le système fonctionne aussi si le joueur s'éloigne.

---

## M6 — Simulation hors champ ⭐

> Les sauvegardes sont reportées en **V0.1** (voir la section dédiée après M7).

### Simulation indépendante du rendu

- [x] Distinguer chargement **visuel** et existence **logique** des usines : `SimWorld` contient tout, l'affichage des bâtiments est chargé à 150 m et déchargé à 170 m.
- [x] Garder en mémoire les machines actives hors champ (simulation complète, pas d'agrégat nécessaire à cette échelle).
- [x] Valider la production pendant que les entités visuelles sont déchargées (la simulation ignore l'affichage ; overlay « Affichage : x/y chargés »).
- [x] Vérifier qu'une reconnexion visuelle n'entraîne pas de duplication d'objets ni de reset du progrès (l'affichage est recréé à partir de l'état de simulation, jamais l'inverse).
- [x] Ajouter un test headless : N ticks simulés sans rendu → production attendue (chaîne extracteur → four → coffre, hub).

**Validation M6**

- [x] Un test de simulation hors champ donne la production attendue.
- [ ] S'éloigner puis revenir ne duplique ni ne réinitialise rien (garanti par construction ; à confirmer en jeu).

---

## M7 — Vertical slice jouable et stabilisation ⭐

### UX minimale

- [x] Lancement direct dans un monde, seed en argument (`cargo dev -- --seed 42`), aléatoire par défaut ; `--demo` pour la scène standard.
- [x] Indication des contrôles et raccourcis à l'écran (H : aide complète, rappel permanent en bas à gauche, bandeaux contextuels).
- [x] Barre de construction simple → **menu de construction** (B) : extracteur, générateur, four, coffre, poteau, hub, convoyeur, modules.
- [x] Survol/sélection d'une machine : aide sous le réticule + panneau (E) avec énergie, inventaires, progression, modules.
- [x] Couleurs / icônes cohérentes pour `actif`, `hors tension`, `bloqué`, `invalide` (voyants vert/orange/rouge/gris, fantôme vert/rouge, ports bleu/jaune).
- [x] Messages d'erreur utiles plutôt que des plantages silencieux (motifs de refus dans les bandeaux et panneaux).
- [x] Outils de test accessibles par raccourci : T (temps), G (minerais), I/O (machine visée), F3 (overlay), listés dans l'aide (H).
- [x] **Passe de lisibilité** (`docs/visual-style.md`) : une couleur par famille de bâtiment, silhouettes distinctes (générateur ≠ extracteur), flèches de sens sur les convoyeurs, voyant rouge clignotant sans énergie, ciel atmosphérique + éclairage physique + bloom, roche réservée aux falaises, police avec accents.
- [x] Outil de capture : F12 en jeu, `--screenshot` pour 3 vues fixes automatiques.
- [ ] **↗** Vrai travail artistique (modèles, textures, shaders, végétation, sons, animations) : **après la V0.1**, une fois les bâtiments figés.

### Qualité

- [x] Ajouter tests d'intégration du cycle complet de production (extracteur → four → coffre ; scène de démo → hub).
- [x] Créer une scène test standard avec plusieurs machines (`--demo`, `src/scene.rs`, testée sur 16 seeds).
- [x] Ajouter une seed de référence et tests de déterminisme (relief, rochers, gisements).
- [ ] Profiler séparément CPU simulation, génération, rendu, collisions et mémoire (simulation, génération, maillage et FPS mesurés ; collisions et mémoire non instrumentées).
- [x] Mesurer les performances avant d'ajouter LOD avancé, threading complexe ou optimisations ECS (`docs/known-issues.md` : rien n'est nécessaire).
- [x] Tester le comportement à faible FPS et pendant les pauses (ticks fixes, test d'indépendance au regroupement des ticks).
- [x] Tester monde vide, monde à nombreux câbles et machines (test de charge 1 000 bâtiments : 38 µs/tick ; réseau en grille spatiale).
- [x] Documenter les bugs connus et les contournements (`docs/known-issues.md`).
- [x] Préparer une build de démonstration et une courte procédure de reproduction (README, section « Démo »).

### Critères d'acceptation V0

- [x] **Créer une partie** avec seed et voir un terrain lisse.
- [x] **Marcher / regarder / construire** sans passer par un outil externe.
- [x] **Trouver un gisement infini** et poser un extracteur.
- [x] **Produire de l'électricité** et alimenter des bâtiments.
- [x] **Transformer une ressource** puis la stocker automatiquement.
- [x] **Brancher/débrancher un module physique** avec effet mesurable.
- [ ] **S'éloigner** et revenir sans perte de simulation.
- [ ] **Jouer plusieurs minutes sans crash** sur une machine de test.
- [ ] **Avoir une boucle plaisante**, même avec seulement 2–3 bâtiments.

---

## V0.1 — Arbre techno primitif + sauvegardes ↗

> Décisions (2026-11-16) : format **RON** via serde, construction **payée en plaques** (remboursée au démontage), **convoyeurs verrouillés** au départ, **plusieurs mondes nommés**. Détails : [`docs/save-format.md`](docs/save-format.md), [`docs/simulation.md`](docs/simulation.md).

### Arbre de technologies primitif

- [x] Paliers débloqués par les livraisons au hub (cumulées, déjà sauvegardées : aucun état en plus) : `simulation/tech.rs`.
- [x] Palier 0 « Départ » (extracteur, générateur, poteau, four, coffre, hub) · 1 « Logistique » 50 fer → convoyeurs · 2 « Assemblage » 150 fer + 100 cuivre → assembleur · 3 « Accélération » 40 engrenages + 20 circuits → module de vitesse · 4 « Rendement » 300 fer + 100 circuits → module d'efficacité · 5 « Industrie » 1 000 fer + 200 engrenages + 200 circuits (vide, prêt pour la suite).
- [x] **Assembleur** (post-V0.1) : recette choisie dans le panneau (engrenage, fil de cuivre, circuit), deux entrées, modules ; les modules se paient en engrenages et circuits.
- [x] Paliers affichés en haut à droite, notification au déblocage, outils verrouillés grisés dans le menu B avec le palier à atteindre.
- [x] Construction payante en plaques de l'inventaire (prix dans le menu et le bandeau), remboursée au démontage avec le contenu (convoyeurs et modules attachés compris). Kit de départ : 50 plaques de fer.
- [x] Mode **créatif** par monde (et pour `--demo`) : tout débloqué, construction gratuite.
- [x] **↗** Remplacer l’attribution des déblocages en Rust par les listes `chapters[].technologies[].unlocks` de l’arbre à cinq chapitres (49 recherches, plans pas encore en jeu marqués « à venir »).

### Sauvegarde

- [x] `SaveGame` **versionné** (`SAVE_VERSION` 1), en RON lisible : `persistence.rs`.
- [x] Seed et version du générateur (le monde est régénéré, pas stocké ; une autre version du générateur est refusée).
- [x] Position, regard, mode marche/vol et inventaire du joueur.
- [x] Bâtiments, positions, rotations et identifiants persistants (`BuildingId`, compteur compris).
- [x] Convoyeurs (objets en transit compris) et modules par identifiants ; réseaux électriques recalculés au chargement.
- [x] Inventaires, tampons, progression des recettes, compteurs de production, livraisons du hub.
- [x] Rochers détruits.
- [x] Écriture **atomique** (fichier temporaire, ancienne version gardée en `.bak`).
- [x] Sauvegarde illisible ou incompatible : message clair à l'écran titre, « Restaurer la copie précédente » si un `.bak` existe (le fichier abîmé est gardé en `.ron.corrupt`).
- [x] F5, sauvegarde automatique toutes les 2 min (hors pause), en revenant au menu et en quittant.
- [x] Jeu fermé : **aucune production hors ligne** (la simulation reprend là où elle s'était arrêtée).
- [x] Tests : sauvegarde → rechargement → 3 000 ticks identiques à la partie d'origine ; versions ; fichiers tronqués ; copie de secours ; noms.
- [x] Écran titre : mondes sauvegardés (jouer, supprimer avec confirmation), nouveau monde (nom, seed, mode), quitter. Menu pause : reprendre, sauvegarder, revenir au menu, quitter.
- [x] Options `--name` (monde lancé en ligne de commande avec emplacement) et `--load` (reprendre un monde sans passer par le titre).

### Options du joueur

- [x] Menu **Options** depuis l'écran titre et le menu pause, enregistré dans `settings.ron` (champs manquants → valeurs par défaut).
- [x] Contrôles : sensibilité de la souris (20 à 300 %), inversion de l'axe vertical, champ de vision (40 à 100°).
- [x] Affichage : plein écran, synchronisation verticale, ombres (désactivées / basses / hautes), halo lumineux, distance d'affichage des bâtiments (75 à 400 m), taille de l'interface (70 à 160 %).
- [x] Partie : sauvegarde automatique (jamais, 1, 2, 5 ou 10 min).
- [ ] **↗** Raccourcis clavier configurables, volume (quand il y aura du son), langue.

**Validation V0.1**

- [x] Après fermeture et relance, la même usine et ses connexions sont retrouvées (vérifié avec `--load` : bâtiments, objets sur les tapis, progression).
- [x] Une sauvegarde interrompue ou invalide ne détruit pas silencieusement l'unique copie valide (test + écran titre).
- [ ] Un palier se débloque en livrant au hub les items demandés : couvert par les tests, **à vérifier en jeu**.
- [ ] Partie complète en mode normal (kit de départ → convoyeurs → modules) jouée en vrai, pour juger les prix.

---

## 3. Checklist transversale (à revisiter à chaque jalon)

### Architecture / code

- [ ] Garder le domaine de simulation aussi indépendant que possible du rendu.
- [ ] Limiter les dépendances croisées entre `world`, `building`, `machines` et `simulation`.
- [ ] Préférer des composants et systèmes explicites plutôt qu'une hiérarchie d'objets opaque.
- [ ] Faire utiliser le même catalogue résolu à la simulation, aux menus et au placement pour les coûts, les recettes et les déblocages.
- [ ] Documenter les invariants : conservation d'items, capacités, puissance, validité des connexions.
- [ ] Rendre les opérations de placement/suppression sûres en cas d'échec partiel.
- [ ] Séparer les mécanismes génériques des règles d'équilibrage.
- [ ] Réduire les allocations répétées dans les boucles de simulation.

### Tests

- [ ] Tester pureté × niveau d'extracteur × temps simulé.
- [ ] Tester les réseaux séparés, reconnectés et surchargés.
- [ ] Tester la conservation des ressources dans les transferts.
- [ ] Tester les modules ajoutés, supprimés et incompatibles.
- [ ] **↗** Tester les sauvegardes chargées sur une nouvelle session (V0.1).
- [ ] Tester plusieurs seeds (dont cas limites) et leurs garanties de ressources.
- [ ] Tester qu'une simulation identique à des FPS différents produit le même résultat.
- [ ] Automatiser au moins un parcours de simulation **headless**, si faisable avec l'architecture choisie.

### Performance / robustesse

- [ ] Définir une cible indicative : **60 FPS en scène simple**, à ajuster selon machine et résolution.
- [ ] Définir une limite de temps de génération acceptable pour le prototype et la mesurer.
- [ ] Instrumenter le nombre de chunks visibles et le nombre de bâtiments simulés.
- [ ] Instrumenter le coût CPU d'un tick industriel et la mémoire associée.
- [ ] Éviter de recalculer tous les réseaux à chaque frame.
- [ ] Éviter un collider complexe pour chaque détail décoratif.
- [ ] Éviter de simuler graphiquement des milliers d'items individuels.
- [ ] Prévoir tests de charge progressifs : 10, 100, puis 1 000 bâtiments **selon besoin**.

### Documentation / suivi

- [ ] Garder ce `TODO.md` à jour lors de chaque session.
- [ ] Créer `CHANGELOG.md` dès qu'il existe une première version testable.
- [ ] Consigner les décisions techniques importantes et leur justification.
- [ ] Ajouter captures ou vidéos courtes des jalons pour vérifier la progression.
- [ ] Reprioriser après chaque démonstration jouable.

---

## 4. Risques majeurs et parades

| Risque | Parade concrète |
|---|---|
| **⚠️** Construire un moteur complet avant un jeu | Priorité à une usine minimaliste jouable |
| **⚠️** Monde immense trop tôt | Commencer à 512 m–1 km, agrandir après profilage |
| **⚠️** Complexité des simulations hors champ | Simulation logique séparée du rendu dès M3 |
| **⚠️** Non-déterminisme de la génération | Seed + configuration/version + tests de référence |
| **⚠️** Modules difficiles à gérer | Points d'attache simples et règles explicites en V0 |
| **⚠️** Dupe/perte dans les convoyeurs | Invariants + transferts atomiques + tests |
| **⚠️** Sauvegardes incompatibles (V0.1) | IDs stables dès la V0, formats versionnés dès la V0.1 |
| **⚠️** Temps de compilation Bevy | Profil dev optimisé pour les dépendances + `dynamic_linking` dès M0 |
| **⚠️** Boucle sans but | Hub qui compte les livraisons dès M5, base de l'arbre techno V0.1 |
| **⚠️** Trop de contenus avant la base | Un gisement, un extracteur, un transformateur, deux modules |
| **⚠️** Refonte lourde après changement de librairie | Versions validées et dépendances encapsulées |

---

## 5. Backlog post-V0 — **ne pas commencer maintenant** ↗

### Progression de l’île au Stargate

Le joueur bâtit son usine et le Stargate sur l’île. Les fusées partent seules exploiter les gisements d’autres planètes et ramènent physiquement leur cargaison à l’usine. Le premier vol ouvre le **milieu de partie**. L’**ouverture du Stargate** marque la fin de la progression principale.

La version jouable définit ses recettes et ses recherches en Rust. Le premier chantier consiste à reproduire sa chaîne extracteur → four → hub depuis les fichiers JSON, puis à étendre cette base chapitre par chapitre. [Simulation actuelle](docs/simulation.md)

#### Charger et valider les catalogues

- [x] Au démarrage, charger les deux fichiers de `assets/data/`, vérifier leur version de schéma et résoudre les identifiants avant de créer ou de restaurer le monde. Indexer séparément les objets, les recettes, les bâtiments, les recherches et les routes. Par exemple, `Foundation` désigne à la fois une recherche et un bâtiment.
- [x] Lire dans `recipes.json` les sources de matières premières, les fluides et réactifs, les composants, les ingrédients, les coûts de construction, les paramètres des missions et les étapes du chantier. Lire dans `technologies.json` l’ordre des chapitres, les conditions de recherche et l’attribution définitive de chaque plan. Vérifier notamment que `LongRange` ouvre uniquement Nivéa et que `PrismProspecting` ouvre Iris. [Catalogue industriel](assets/data/recipes.json) · [Arbre technologique](assets/data/technologies.json)
- [x] Signaler le fichier et l’identifiant en cause si une référence manque, si deux recherches accordent le même plan, si le graphe de prérequis contient un cycle ou si une recette dépasse les prises de sa machine. Vérifier les quantités et les durées positives, y compris pour les variantes qui fabriquent le même objet. Fait dans `src/catalog/` : un catalogue invalide empêche le lancement et liste ses problèmes. La plateforme minière et le chantier sont contrôlés mais gardés sous leur forme brute jusqu’à leurs mécaniques. Reste à vérifier que chaque livraison au hub est obtenable avec les seules recettes des recherches parentes (aujourd’hui : avec n’importe quelle recette).
- [x] **Premier essai en jeu.** Brancher le four, le laminoir, l’assembleur et le broyeur actuels sur le catalogue. Comparer les 24 recettes existantes aux tables Rust pour les entrées, les rendements et les durées à 20 ticks/s. Vérifier une fabrication, sa livraison au hub et la reprise d’un lot en cours après rechargement avant de retirer les tables remplacées. Fait le 2026-11-30 : valeurs identiques au JSON sauf trois noms de recette, tables Rust retirées, tests de sauvegarde-rechargement inchangés et copies des 5 sauvegardes existantes relues sans erreur ; recettes, coûts, puissances, combustibles, débit de l’extracteur et kit de départ lus dans le catalogue (`src/catalog/game.rs`). Les identifiants Rust restent ceux des sauvegardes. Objets en données faits le même jour (voir le journal) : les nouvelles recettes des quatre machines existent en jeu.

#### Brancher les ateliers, les ressources et les réseaux

- [ ] Étendre les inventaires et `src/simulation/production.rs` aux identifiants du catalogue. Respecter l’ordre des entrées, la puissance de la machine, la durée du lot et **une seule sortie par recette**, y compris pour le broyage et le raffinage de chaque minerai. Si la sortie est pleine, réserver la place pour le lot entier avant de consommer les ingrédients. Fait le 2026-11-30 pour le four, l’assembleur, le broyeur et le laminoir. Restent les nouveaux ateliers (dont le raffinage de chaque minerai) et les fluides.
- [ ] Brancher les 29 nouveaux bâtiments sur le menu de construction, le placement et le démontage. Pour chaque atelier, rendre son emprise et ses prises visibles, appliquer son coût et sa puissance, et présenter les recettes utilisables. Placer le gabarit réutilisable dans son logement dédié. Vérifier que deux lots de coussinets utilisent le même creuset et qu’il est récupérable au démontage.
- [ ] Étendre la génération et la prospection aux **19 matières premières de l’île** et aux **4 minerais exclusifs**. Respecter le mode d’acquisition de chaque source, de la récolte manuelle au puits de gaz hélié. Sur plusieurs seeds, vérifier que les captages sont constructibles et que chaque planète possède au moins un gisement compatible avec la foreuse disponible avant son premier vol.
- [ ] Implémenter pompes, conduites, réservoirs et prises dédiées. Chaque réseau transporte un seul fluide. Compter les liquides en litres et les gaz en mètres cubes normaux selon le catalogue. Conserver le pétrole brut existant sur tapis jusqu’à son transfert en raffinerie. Tester une recette combinant solide et fluide, une conduite saturée et une coupure d’alimentation sans perte de matière.
- [ ] **Essai sur l’île.** Automatiser la chaîne bauxite → alumine → aluminium → tôle pour le châssis de fusée. Vérifier séparément le débit de chaque atelier, puis construire la première fusée, sa foreuse, sa soute, son réservoir et produire son plein avec les seules ressources insulaires.

#### Débloquer les cinq chapitres

- [ ] Faire évoluer `src/simulation/tech.rs` pour évaluer ensemble le chapitre ouvert, les recherches parentes, les livraisons cumulées au hub et les premiers retours à quai. Ouvrir le chapitre dès le déblocage de sa route. Au premier retour effectif, enregistrer la provenance une seule fois et réévaluer la recherche de raffinage, même si le tapis de déchargement est plein.
- [ ] Dans l’arbre de recherche (U), afficher par chapitre la condition manquante, les quantités livrées et les bâtiments, recettes, modules, routes ou étapes de chantier accordés. Faire appliquer ces mêmes droits par le menu de construction (B), le sélecteur de recette, la plateforme et le chantier. Une route connue affiche aussi ce qui manque pour partir.

| Chapitre | Recherches | Recettes | Bâtiments | Essai de passage en mode normal |
|---|---:|---:|---:|---|
| 1 · Île | 32 | 182 | 35 | Démarrer avec 50 plaques de fer. Cartographier, atteindre le calcul quantique puis la construction aérospatiale. « Extraction orbitale » ouvre Aster et autorise la pose du socle du Stargate. |
| 2 · Aster | 5 | 56 | 2 | Rapporter le rutile, le raffiner sur l’île puis livrer 16 alliages de titane orbital pour les rotations. Les branches transport et outillage conduisent à « Prospection longue portée », qui ouvre Nivéa. |
| 3 · Nivéa | 4 | 26 | 2 | Transformer le pyrochlore en niobium, puis fabriquer les capteurs de flux. Livrer 2 capteurs et 1 tête de carottage pour ouvrir Iris et débloquer le carottier pour géodes. |
| 4 · Iris | 4 | 44 | 2 | Transformer les cristaux prismatiques en optiques de référence. La métrologie spectrale et les aimants supraconducteurs permettent d’engager en parallèle l’assemblage de l’anneau et la recherche qui ouvre Umbra. |
| 5 · Umbra | 4 | 39 | 1 | Transformer le minerai résonant en tuiles et lentilles, asservir les stabilisateurs puis raccorder et charger le Stargate sur l’île. |

Les colonnes comptent les plans accordés **dans** le chapitre. Tous les acquis des chapitres précédents restent utilisables.

#### Première recherche jouée — Cartographie et prospection

- [ ] Garder « Fondations industrielles » acquis à la création du monde. Rendre **Cartographie et prospection** seule accessible ensuite. Faire dépendre **Logistique mécanisée** et **Laminage et tréfilage** de cette découverte. **Taille de la pierre** vient après **Assemblage industriel**, car la brique se fabrique à l’assembleur. Conserver le cumul des livraisons déjà faites au hub.
- [ ] Proposer **5 minerais de fer brut** au hub pour terminer la recherche. Le joueur peut les prendre dans l’extracteur puis les livrer à la main. Le premier objectif à l’écran indique l’objet, la quantité et le lieu de livraison.
- [x] **Écran de carte (M)**, déjà disponible sans recherche : relief ombré, courbes de niveau tous les 20 m, joueur et direction, bâtiments, zoom autour du curseur, glisser, F pour recentrer, coordonnées et altitude sous le curseur. En créatif, tous les gisements ; en debug, clic droit pour s'y téléporter. [Carte](src/ui/map.rs)
- [x] Débloquer ensemble la **carte entière de l’île** et le plan de la **station de prospection** (verrouillée derrière `Cartography` / `island_map`, ouverte en créatif). À la première ouverture, montre côtes, relief et joueur ; les gisements apparaissent au fil des relevés (`SimWorld.surveyed_deposits`, sauvegardés) et restent consultables partout même station éteinte ou démontée.
- [x] Permettre de construire la première station avec des plaques de fer produites dès le départ (10 plaques de fer). Dans son panneau, montre sa portée et propose « Lancer un relevé ». Sur la carte, prévisualise la zone couverte par chaque station posée. À la fin du relevé, enregistre les gisements dans le rayon (sans doublon).
- [x] **1 kW pendant 10 secondes** (200 ticks à pleine alimentation), rayon initial de **60 m** (lus dans `recipes.json`), **consommation nulle au repos**. Un seul brûleur à biomasse suffit. Progression conservée en cas de coupure de courant.
- [ ] **Validation en mode normal.** Depuis une nouvelle partie, obtenir la carte avant les convoyeurs. Relever un gisement, déplacer la station, en relever un deuxième et retrouver les deux après rechargement (couvert par les tests, **à vérifier en jeu**).

#### Recherche facultative — Tri automatisé

- [ ] Ajouter après **Électronique de base** une recherche qui débloque le **répartiteur intelligent**. Utiliser des circuits ordinaires pour la recherche et pour la construction. Afficher le nœud au bout d’une branche de l’arbre. Aucune technologie ultérieure, recette obligatoire, plateforme ou étape du Stargate ne doit le demander.
- [ ] Avec les livraisons cumulées actuelles, le tri pourra se débloquer au passage. Laisser le joueur suivre un autre objectif dans le HUD et finir la partie sans jamais construire de répartiteur intelligent.
- [ ] Reprendre la géométrie du répartiteur existant (une entrée, trois sorties). Dans le panneau, identifier les sorties par leur côté réel et permettre d’affecter à chacune un objet ou le rôle « trop-plein ». Montrer la règle sur le port visé, y compris après rotation du bâtiment.
- [ ] Acheminer d’abord vers une sortie filtrée disponible pour cet objet. Si plusieurs sorties correspondantes sont libres, alterner entre elles. Si aucune ne peut accepter l’objet, essayer le trop-plein. Si celui-ci est absent ou saturé, retenir l’objet en tête de file. Un changement de filtre s’applique aux objets encore dans le bâtiment.
- [ ] **Validation.** Envoyer engrenages et circuits sur le même tapis. Les engrenages vont en priorité à l’assembleur, les circuits dans leur coffre et les engrenages excédentaires au hub. Bloquer les trois sorties puis les rouvrir et compter les objets. Vérifier aussi qu’une partie qui ignore cette recherche peut atteindre la porte. Les croisements de convoyeurs restent autorisés.

#### Recherche électrique — Régulation du réseau

- [x] Placer **Régulation du réseau** après **Stockage électrochimique**. Débloquer un **banc d’accumulateurs** (`AccumulatorBank`) construit avec des batteries, du cuivre et des circuits (coût et caractéristiques lus dans `recipes.json`).
- [x] À chaque tick, servir les machines en priorité (`PowerGrid::update_balance_with_accumulators`). Le banc charge sur le surplus et décharge sur le déficit, dans les limites de sa capacité et de sa puissance. La charge réelle entre dans `demanded_w` et donc dans le combustible brûlé par les générateurs. Deux bancs d’un même réseau ne se chargent jamais mutuellement.
- [x] Vide à la pose : **3 MJ** de capacité, **50 kW** en charge ou en décharge (couvre un déficit de 50 kW pendant **60 secondes simulées**). Panneau dédié : énergie restante, puissance instantanée, sens du flux et autonomie au déficit actuel (plus résumé sur la ligne réseau de chaque bâtiment).
- [x] **Validation.** Tests unitaires complets : charge + consommation de combustible, coupure de production (60 s exactes sur un four de 50 kW puis chute à 0 %), isolation/reconnexion sans perte, sauvegarde RON à mi-charge au joule près, non-transfert entre deux bancs.

#### Milieu de partie — Plateforme de fusées minières

Une plateforme installée sur l’île s’améliore sur place. Le joueur choisit **planète, gisement, équipement et ordre de départ**. La mission suit le temps simulé, y compris lorsque le joueur s’éloigne. Sa progression s’interrompt en pause et à la fermeture du jeu.

| Niveau de la plateforme | Recherche et coût d’amélioration | Capacité à livrer |
|---|---|---|
| **I · Extraction orbitale** | Après la construction aérospatiale, atteindre au hub 6 processeurs quantiques et 2 baies avioniques. Poser la plateforme au coût du catalogue. | Un poste à quai, départ manuel vers Aster. |
| **II · Rotations minières** | Après le raffinage d’Aster, atteindre au hub 16 alliages de titane orbital. Installer 1 `RotationKit` à quai. | Un poste à quai, ravitaillement et rotations automatiques. |
| **III · Prospection longue portée** | Après transport spatial et outillage minier, atteindre au hub 2 centrales de navigation et 2 entraînements de forage profond. Installer 1 `RangeKit` à quai. | Trois postes à quai avec affectations indépendantes. Ce niveau dessert Nivéa, puis Iris et Umbra à mesure que leurs routes s’ouvrent. |

- [ ] **Préparer une mission.** Le panneau présente pour chaque cible le minerai attendu, le temps aller/extraction/retour, le chargement maximal et le coût du voyage complet. Indiquer précisément ce qui manque pour partir. Garantir une première cible exploitable sur chaque seed.
- [ ] **Simuler un cycle.** Suivre les états prête → aller → extraction → retour → déchargement. Réserver la fusée et débiter le voyage une seule fois au départ. Remplir sa soute sur le temps d’extraction prévu. Montrer le décollage et l’atterrissage sur l’île.
- [ ] **Recevoir la cargaison.** Le retour rend tout le lot disponible dans la soute à quai. La sortie de la plateforme l’évacue au débit du convoyeur. Un tapis plein laisse le reliquat en soute. Afficher le minerai restant et le motif d’attente.
- [ ] **Piloter les rotations.** Au palier II, repartir dès que la soute est vide, la cible valide et le plein disponible. « Arrêter après ce vol » ramène la cargaison et désactive le départ suivant. Au palier III, conserver une cible, un équipement et une soute propres à chaque fusée. Deux retours simultanés attendent leur tour au déchargement.
- [ ] **Améliorer sur place.** Afficher le coût du palier suivant et appliquer l’amélioration à quai. Conserver le branchement des tapis, les stocks et les affectations. Pour un démontage, demander d’abord le retour des fusées et le retrait des cargaisons.
- [ ] **Validation.** Faire un vol manuel et retrouver exactement le lot annoncé en sortie. Enchaîner trois rotations automatiques, bloquer le tapis pendant un retour, puis libérer la sortie. Recharger une sauvegarde en vol et à quai avec une soute à moitié vide. Comparer cargaisons, consommables et nombre de départs avec la même mission jouée sans interruption.

#### Vérifier les quatre premiers vols

- [ ] Avant chaque premier départ, vérifier dans la simulation que la plateforme, son amélioration, la fusée, la navigation, la foreuse, la soute, le réservoir et le plein peuvent être obtenus en interdisant toute cargaison de la destination visée et des suivantes. Vérifier aussi qu’un équipement incompatible empêche le départ et conserve le plein.
- [ ] Comparer chaque trajet aux lots et aux temps de `mining_platform.routes`. Sur Aster, avec la petite soute et un quai libre, débiter 16 L au départ, rapporter 24 unités de rutile et mesurer 172 secondes pour le cycle complet, déchargement compris. Pour les autres routes, reprendre leurs équipements et leurs quantités propres dans le catalogue.
- [ ] Équilibrer chaque route avec deux mesures distinctes : le **lot reçu par retour** et le **débit moyen** (lot divisé par le cycle complet, déchargement inclus). En partie, comparer une grosse soute et des rotations plus fréquentes. Vérifier que ce choix change la taille de stockage ou le nombre de machines nécessaires à quai.

#### Objectif final — Chantier du Stargate sur l’île

- [ ] Rendre le chantier visible dès la première phase spatiale. Permettre de choisir son emplacement et de poser le socle avec les moyens du milieu de partie. Le panneau présente dès lors la silhouette finale, l’étape active, les pièces déjà livrées et la prochaine provenance à débloquer.
- [ ] **Assembler l’anneau.** Affecter les 3 segments d’assise, 4 segments latéraux et 2 segments de couronne aux 9 emplacements définis dans `stargate.stages`. Les livraisons manuelles et par tapis remplissent le même chantier. Chaque segment terminé apparaît sur le socle et reste visible en quittant la zone.
- [ ] **Installer les stabilisateurs.** Réserver 4 stabilisateurs de phase au chantier et indiquer la contribution des quatre planètes dans le panneau. Une entrée saturée ou un objet incompatible reste sur le tapis. Les 2 stabilisateurs livrés au hub pour « Alimentation du Stargate » comptent uniquement pour la recherche.
- [ ] **Raccorder, charger et ouvrir.** Installer 2 coupleurs de puissance et 1 console d’ouverture. Accumuler 180 MJ au rythme de la puissance réellement reçue, plafonnée à 300 kW (10 minutes simulées à pleine puissance). Conserver la charge lors d’une coupure. L’activation manuelle ouvre la porte et émet `StargateOpened` une seule fois.
- [ ] **Validation de bout en bout.** Commencer le chantier avant d’avoir accès à tous ses matériaux, puis l’achever grâce aux retours de plusieurs planètes. Sauvegarder après un segment et durant la charge. Au retour, retrouver la même géométrie, les mêmes stocks et la même énergie. Recharger après l’ouverture et retrouver la porte active.

#### Intégration et équilibrage de la progression

- [ ] Distinguer dans l’interface les **livraisons cumulées au hub** (recherche), le **prix payé à la construction** et les **pièces réellement déposées au chantier**. Mettre à jour les cartes de recherche, le menu de construction et les indications de démarrage à chaque palier livré.
- [ ] **Migrer les sauvegardes RON.** Dans `src/persistence.rs`, relire une partie de la version précédente avec ses anciens identifiants de recettes et de bâtiments. Préserver les livraisons au hub, les stocks, les lots en cours, les connexions et les plans acquis. Une usine ayant déjà la logistique retrouve la carte. Garantir l’accès aux nouvelles sources sur son île en conservant les gisements exploités et leurs extracteurs.
- [ ] **Vérifier la reprise.** Sauvegarder puis recharger avant et après un premier retour, avec un gabarit installé, un réservoir partiellement rempli, une fusée en vol et une étape du chantier entamée. Comparer stocks, droits de recherche, progression des lots, carburant, charge et état de la porte à une partie jouée sans interruption.
- [ ] **Tester les blocages de progression.** Pour chaque recherche, vérifier que ses livraisons sont réalisables avec ses prérequis et les retours déjà autorisés. Depuis les 50 plaques initiales, jouer les cinq chapitres en mode normal jusqu’à `StargateOpened`, en payant les constructions, les améliorations et chaque plein. Refaire le parcours en ignorant le tri intelligent. En créatif, vérifier l’accès direct aux cinq chapitres et aux trois niveaux de plateforme.
- [ ] Chronométrer en mode normal la première carte, le premier relevé, le premier vol, le passage aux rotations et la charge finale. Reporter les ajustements de coût, de capacité ou de durée dans le catalogue concerné, puis rejouer les passages de chapitre.

### Monde

- [ ] Ajouter davantage de biomes, végétation, météo et variations de relief (5 biomes faits).
- [ ] Générer des grottes / falaises en surplomb par maillages dédiés si besoin.
- [ ] Agrandir la carte et enrichir les points d'intérêt.
- [ ] Ajouter ressources spécifiques à certaines régions, avec quotas garantis.
- [ ] Améliorer LOD, streaming et occlusion si les mesures le justifient.

### Industrie

- [ ] Multiblocs, modules de nouveaux types et chaînes de modules.
- [ ] Plusieurs vitesses de traitement, parallélisme, surcadencement.
- [ ] Intégrer les familles d’ateliers et leurs variantes de fabrication. [Ateliers, ressources et réseaux](#brancher-les-ateliers-les-ressources-et-les-réseaux)
- [ ] Étendre le réseau avec tensions, transformateurs et pertes éventuelles. Le banc d’accumulateurs est détaillé dans « Régulation du réseau ».
- [ ] Mettre en service le pompage et le stockage des fluides du catalogue. [Essais de production et de transport](#brancher-les-ateliers-les-ressources-et-les-réseaux)
- [ ] Étudier les convoyeurs courbés. Le répartiteur et le fusionneur simples existent déjà. Le tri programmable est détaillé dans « Tri automatisé ».
- [ ] Contrôle logique / capteurs / conditions d'activation.

### Logistique avancée

- [ ] Trains, rails, embranchements, gares, planification et signaux.
- [ ] Drones, stations, charge et itinéraires.
- [ ] Carte stratégique des flux et des débits.

### Jeu / confort

- [ ] Relier l’arbre de recherche aux cinq chapitres et équilibrer les branches après les premiers vols. [Conditions de déblocage](#débloquer-les-cinq-chapitres)
- [ ] Modes de jeu, coûts de construction et équilibrage.
- [ ] Plans de construction (blueprints), copier-coller, annuler/refaire.
- [ ] Ajouter des statistiques et des vues de réseaux à la carte de l’île débloquée par « Cartographie et prospection ».
- [ ] Filtrer ou rechercher les recettes dans le panneau des machines à recettes (utile depuis le passage à 96 recettes en jeu), et affiner les abréviations/couleurs des objets du catalogue au-delà du repli `short_symbol` / `generated_rgb`.
- [ ] Améliorer la manipulation de l’inventaire (séparation de pile, `Maj+clic`) et éviter la perte silencieuse d’objets au démontage quand l’inventaire est plein.
- [ ] Son, animations, effets visuels et direction artistique aboutie.
- [ ] Textures de sol et de rochers (UV du terrain déjà prêtes, en mètres / 16).
- [ ] Support manette, accessibilité et options graphiques.
- [ ] Multijoueur : seulement après stabilisation des IDs, simulation et sauvegardes.

### Vidéos, visuel et partage

- [x] **Mode caméra propre / cinéma :** `F1` masque le HUD (réticule, objectif, aide, notifications, barre de construction) sans toucher au debug `F3`, et lisse le regard + l'inertie en vol pour des travellings fluides (`src/cinema.rs`). Reste à régler les constantes `CINEMA_LOOK_RATE` / `CINEMA_FLY_RATE` (`src/player/mod.rs`) à l'usage.
- [ ] **Modèles Blender prioritaires (`assets/models/`, `art/blender_kit.py`) :** remplacer les primitives Bevy des bâtiments les plus visibles en usine avec animations `Idle` / `Working` — en priorité **Assembleur**, **Hub** et **Centrale à charbon** (puis brûleur à biomasse, laminoir, broyeur).
- [ ] **Première passe audio minimale :** sons simples de pose/démontage, extracteur laser, four et ambiance légère pour donner du relief aux vidéos et démos (puis réglage de volume dans les options).
- [ ] **Dépôt public et vitrine :** publier le dépôt distant (avec exécution réelle de la CI GitHub et lien propre à partager sous les vidéos).

---

## 6. Première session de développement — démarrage immédiat

> **Ne faire que ceci pour commencer.** Le but est de passer de « l'idée » à « une fenêtre 3D dans laquelle je peux bouger ».

- [x] Initialiser Git et Cargo dans `Project-ascension`.
- [x] Ajouter Bevy dans une version vérifiée comme stable/compatible, et l'épingler.
- [x] Configurer le profil dev pour réduire les temps de compilation.
- [x] Ouvrir une fenêtre 3D et afficher un sol plat.
- [x] Ajouter un cube, une lumière et une caméra.
- [x] Implémenter une caméra libre : WASD/ZQSD selon le clavier, souris pour regarder autour.
- [x] Afficher la position du joueur en debug.
- [x] Lancer `cargo fmt --check`, `cargo clippy`, `cargo test`.
- [ ] Faire un premier commit : `feat: initial 3d sandbox prototype`.
- [ ] Faire une capture du prototype et noter le prochain obstacle concret.

**Prochaine session ensuite :** remplacer le sol plat par une heightmap basée sur une seed, sans encore coder l'intégralité de l'industrie.

---

## 7. Journal de bord

| Date | Jalon | Ce qui fonctionne | Bloquant / prochaine action |
|---|---|---|---|
| 2026-11-15 | Cadrage | TODO revu : nom Project Ascension, V0 = test perso, saves + techno en V0.1, placement en M2 | Initialiser le projet (section 6) |
| 2026-11-15 | M0 | Bevy 0.20.1, fenêtre 3D, sol + cube + piliers, caméra libre, pause, overlay F3, tick fixe 20 Hz, 8 tests, fmt/clippy OK | Valider la caméra en jeu, premier commit, pousser sur GitHub pour lancer la CI |
| 2026-11-15 | M1 (relief) | Heightmap 512 m déterministe, 64 chunks sans fissures, mer, couleurs sol, mode marche + gravité, seed en argument, 34 tests | Juger le relief et la marche en jeu ; ensuite affichage par distance et rochers destructibles |
| 2026-11-15 | M1 (rochers) | Relief et marche validés en jeu. 87 rochers (seed 42), collisions, visée + destruction, vitesse dans l'overlay, 42 tests | Valider M1 en jeu ; reste l'affichage par distance (à mesurer), puis M2 |
| 2026-11-15 | M2 | Gisements infinis (8 fer + 5 cuivre, fer de départ garanti), mode construction (fantôme, rotation, fondation auto), extracteurs à débit entier, sortie bornée, accélération du temps, 69 tests | Valider en jeu la pose et le débit sur quelques minutes accélérées ; puis M3 (énergie) |
| 2026-11-15 | M2 (inventaire) | Inventaire joueur (Tab), panneau d'extracteur (E) avec « Tout prendre », état « menu » où la simulation continue, 73 tests | Valider les menus en jeu ; puis M3 (énergie) |
| 2026-11-15 | M3 | Générateur, poteaux (10 m) et câbles, réseaux en graphe, satisfaction proportionnelle, four (minerai → plaque), barre 1–4, panneaux par machine avec marche/arrêt, 97 tests | Valider la chaîne générateur → poteau → extracteur / four en jeu ; puis M4 (modules) |
| 2026-11-15 | M3 + M5 (partiel) | Chaîne M3 validée en jeu. Menu de construction (B), coffre, convoyeurs point à point avec objets visibles, glisser-déposer, 111 tests | Valider convoyeurs et glisser-déposer en jeu ; puis M4 (modules) et le hub |
| 2026-11-15 | M4 | Convoyeurs et ports validés en jeu. Modules vitesse / efficacité sur le toit (2 emplacements), stats additives, retrait depuis le panneau ou au clic droit, 123 tests | Valider les modules en jeu ; puis le hub (M5) et M6 (hors champ) |
| 2026-11-15 | M5 + M6 | Modules validés en jeu. Hub de livraison + 5 objectifs (suivi, notification), affichage des bâtiments déchargé au-delà de 170 m sans toucher à la simulation, 128 tests | S'éloigner puis revenir en jeu ; puis M7 (UX minimale, stabilisation) |
| 2026-11-15 | M7 | Hub validé en jeu. Four : entrée et sortie opposées. Aide (H), scène de démo (`--demo`), outil G, coût du tick dans l'overlay, test de charge (1 000 bâtiments : 38 µs/tick), bugs connus, 133 tests | Valider : s'éloigner/revenir, plusieurs minutes sans crash, boucle plaisante ; puis V0.1 (sauvegardes + arbre techno) |
| 2026-11-16 | M7 (lisibilité) | Couleurs par famille, silhouettes, flèches sur les tapis, voyant clignotant, atmosphère + éclairage physique + bloom (60 FPS), terrain recoloré, police avec accents, captures F12 / `--screenshot`, 138 tests | Lisibilité validée en jeu. 2 h simulées à ×100 (≈ 144 000 ticks) sans crash. Reste : s'éloigner/revenir, quelques minutes de jeu réel, boucle plaisante ; puis V0.1 |
| 2026-11-16 | V0.1 | Sauvegardes RON versionnées (atomiques, copie de secours), écran titre multi-mondes, menu pause, F5 + autosave, paliers débloqués par le hub, construction payée/remboursée, mode créatif, `--name` / `--load`, captures des menus, 152 tests | Jouer une partie normale complète pour juger les prix et le rythme des paliers |
| 2026-11-16 | V0.1 (options) | Les deux modes testés en jeu (« ça va plutôt bien »). Menu Options (titre + pause) : souris, champ de vision, plein écran, vsync, ombres, halo, distance d'affichage, taille de l'interface, autosave ; `settings.ron`, 157 tests | Jouer une partie normale complète pour juger les prix et le rythme des paliers |
| 2026-11-18 | Post-V0.1 (assembleur) | Modèles Blender extracteur + four animés. Assembleur : 3 recettes (engrenage, fil, circuit) calées sur 30/min, 2 entrées (convoyeur sur l'entrée visée), paliers et prix des modules revus, démo étendue (four → assembleur → hub), 171 tests | Jouer une partie normale jusqu'aux circuits pour juger le rythme ; ensuite séparateurs/fusion de tapis ou énergie (carburant, batteries) |
| 2026-11-18 | Post-V0.1 (profondeur) | Table de recettes générique (`CraftRecipe::def`, une sortie par recette, sans sous-produit), machines à recettes : laminoir (fils, tiges), assembleur à 3 entrées (moteur électrique), broyeur (minerai ×2, fondu en 1 s). Machines payées en composants, recherche « Broyage du minerai », anciennes sauvegardes compatibles, 178 tests | Jouer jusqu'au broyeur pour juger le rythme ; ensuite séparateurs/fusion de tapis (le broyeur nourrit un seul four par tapis) |
| 2026-11-18 | Post-V0.1 (énergie) | Végétation (arbres, buissons, récolte → biomasse, worldgen v4 compatible v2/v3), brûleur à biomasse 80 kW, centrale à charbon 200 kW posée au bord de l'eau (prise d'eau, pilotis) + 3 gisements de charbon côtiers, combustible brûlé selon la charge du réseau, générateur sans combustible réservé au créatif, menu de construction en onglets (1 à 5), 194 tests | Jouer le démarrage à la biomasse puis la centrale à charbon ; ensuite séparateurs/fusion de tapis |
| 2026-11-18 | Post-V0.1 (fondations + répartition) | Fondations 4 × 4 m sur grille mondiale (niveaux au demi-mètre, prolonger par le côté, empiler par le dessus, bâtiments posés à plat, démontage interdit si occupée, marche 55 cm). Répartiteur (1 → 3) et fusionneur (3 → 1) à tour de rôle, convoyeurs à port de sortie (`from_port`), passes livraison/chargement groupées, 201 tests | Jouer : plateformes et répartition ; ensuite rampes/escaliers, filtre de tri, ou paliers d'énergie |
| 2026-11-22 | Post-V0.1 (île + console) | Île de 8 × 8 km (relief continental, côte circulaire), terrain en tuiles à niveaux de détail, rochers/plantes/gisements affichés autour du joueur, index spatial, ×64 gisements, taille de carte sauvegardée (anciennes parties à 512 m), `--size 512`. Console de commandes en debug (T ou /) : `/tp`, `/give`, `/speed`, `/creative`…, 213 tests | Jouer sur l'île : marcher, voler, `/tp` pour juger les distances et le rythme de démarrage ; puis chapitre 1 |
| 2026-11-22 | Post-V0.1 (herbe + carte) | Herbe en touffes low-poly autour du joueur (un maillage par case de 16 m, refaite autour des bâtiments posés). Carte de l'île (M) : relief ombré, courbes de niveau, joueur, bâtiments, zoom et déplacement, coordonnées ; gisements en créatif, téléportation au clic droit en debug. Vue « carte » ajoutée à `--screenshot`, 220 tests | Juger la densité de l'herbe en marchant ; puis chapitre 1 (Cartographie verrouille la carte, station de prospection) |
| 2026-11-26 | Post-V0.1 (perf rendu) | Modèles .glb embarqués dans le binaire (la build release les perdait hors `cargo run`). `--bench` : vues tenues 4× plus longtemps, FPS moyen et pire frame par vue, rendu continu sans focus, alerte sur capture noire. Mesures : rendu limité par la carte graphique (≈ 55-65 FPS en 1440p sur M4, moins à chaud), ombres + MSAA + halo = la moitié de l'image (≈ 8 ms), herbe/arbres/rochers négligeables. Nouveaux réglages : résolution de la vue 3D (50 à 100 %, interface nette), anticrénelage (MSAA ×4 / FXAA / aucun), ombres basses en filtrage 2 × 2, 247 tests | Choisir des réglages par défaut plus légers (ombres moyennes, FXAA ou SMAA) ; puis chapitre 1 |
| 2026-11-30 | Chapitre 1 (catalogues) | `src/catalog/` charge `recipes.json` et `technologies.json` au lancement, avant tout monde : lecture stricte (clés inconnues refusées), résolution des identifiants en index typés (un espace de noms par famille), contrôles de cohérence. Les fichiers actuels passent tous les contrôles (360 objets, 347 recettes, 42 bâtiments, 49 recherches, 4 routes). Erreurs listées avec fichier et identifiant, 263 tests | Brancher le four, le laminoir, l’assembleur et le broyeur sur le catalogue (premier essai en jeu) |
| 2026-11-30 | Chapitre 1 (JSON en jeu) | Recettes, four, coûts, puissances, combustibles, débit de l’extracteur et kit de départ lus dans `recipes.json` (valeurs identiques, sauf trois noms de recette). Arbre de recherche lu dans `technologies.json` : 49 recherches, Cartographie (5 minerais de fer) avant Logistique et Laminage, Taille de la pierre après Assemblage, Métallurgie de l’or après Électronique ; mode normal jusqu’au calcul quantique comme avant. Écran de l’arbre disposé automatiquement, vue `technologies` dans `--screenshot`, objectif du HUD toujours réalisable, 266 tests | Objets en données (`ItemKind` → identifiants du catalogue, sauvegardes compatibles), pour faire exister les 300 composants et les recettes des nouveaux ateliers |
| 2026-11-30 | Objets et recettes en données | `ItemKind` et `CraftRecipe` désignent les entrées du catalogue : 335 objets sur tapis et 96 recettes sur les quatre machines existantes (24 avant). Sauvegardes au même format (copies des parties existantes réécrites à l’identique). Objets sans chaîne de production toujours annoncés « pas encore en jeu ». Liste de recettes défilante, 270 tests | Nouveaux ateliers : en mode normal la progression s’arrête avant `ProcessChemistry` (26 recherches sur 49), faute de verre clair (four céramique) et de tronçons de conduite (presse) |
| 2026-12-04 | Ateliers (Toolmaking + Glassworks) | Presse, tour et fraiseuse, fonderie, bobineuse et four de verrerie jouables : un seul chemin générique (`CrafterKind::ALL`, dimensions, prises 1/2/3 selon les recettes, modèle à couleur par atelier), texte lu dans le catalogue. 161 recettes sur 8 machines (96 avant). Recherches faisables en normal : 26 → 28 sur 49 (ProcessChemistry, CompositeEngineering). Sauvegardes récentes relues à l'identique, 272 tests | Mur suivant : les fluides (`CuttingOilCartridge` sort du réacteur de procédé). Restent des ateliers solides sans bâtiment : banc d'alignement, autoclave, ligne de microfabrication, hall d'intégration… |
| 2026-12-04 | Porte des étoiles + visite guidée (vidéo) | Décor animé (anneau, 9 chevrons, horizon des événements qui s'ouvre) posé par `--showcase` (graine 42) sur un site plat trouvé par `find_gate_site`. Caméra sur rails (F2, 74 s, interpolation de Hermite, jamais sous le terrain) qui déclenche l'ouverture de la porte ; F4 rejoue la séquence ; F1 = caméra propre. Vues de capture `visite-*` et `porte-*`. Tests : séquence, rail, site de porte sur la graine 42 | La porte n'existe que dans une vitrine neuve (pas dans une sauvegarde rechargée). Quelques images à ~34 ms sur 3 vues de la visite |
| 2026-12-05 | Cycle jour/nuit (`world/daynight.rs`) | Jour de 20 min de jeu, déduit des ticks simulés (rien à sauvegarder, pause et menus suivis). Soleil est→sud→ouest, lune en face (seconde lumière, ombres d'un seul astre à la fois), étoiles qui tournent, voile sombre sur le ciel de nuit, exposition qui s'ouvre, brume et ambiance bleutées (`mood.rs` lit `Daylight`). F6 = moment suivant, F7 = figer l'heure, ligne « Heure » dans F3. Option « Cycle jour/nuit » (Partie) : désactivé, il fait toujours jour (10 h) et F6/F7 sont ignorées. Vues de capture `midi/aube/crepuscule/nuit…`. 289 tests | Heure sautée/figée non sauvegardée (retour à l'heure des ticks au rechargement). Une nouvelle partie démarre à 8 h. Cycle joué en direct par l'utilisateur, fonctionne |
| 2026-12-05 | Fluides (`simulation/fluids.rs`) | Pompe à eau douce (dos à l'eau), prise d'air, réservoir, conduites posées comme les tapis (40 m max, 1 section / 4 m), un fluide par réseau, partage instantané sans pression. Réacteur de procédé, colonne de fractionnement, cuve d'électrolyse ; recettes à fluides du catalogue jouables (produit objet ou fluide). Onglet « Fluides », prises vertes, conduites colorées par fluide, panneaux et boutons « Vider ». Recherches faisables en normal : 28 → 30 sur 49 (huile de coupe → PrecisionEngineering, Microfabrication). 5 sauvegardes relues à l'identique, 300 tests | Mur suivant : LaunchEngineering (FlightComputer, AvionicsRack). Ligne de microfabrication (Cleanroom) sans bâtiment. Beaucoup de recettes à eau demandent des matières brutes absentes (sel gemme, argile…). La capacité des cuves est sauvegardée : changer `capacity_units` dans le JSON ne touche pas les réservoirs déjà posés. Joué en direct par l'utilisateur : pompe + conduite, la conduite devient bleue |
| 2026-12-05 | Ateliers de précision + gabarits | Banc d'alignement, autoclave à composites et ligne de microfabrication (chemin générique des ateliers). Logement de gabarit sur chaque machine à recettes : creuset et photomasque exigés, jamais consommés (3 recettes de plus : monocristal de silicium, tranche gravée, coussinets moulés). Vérifié avant : toutes les matières brutes de l'île existent déjà sauf le gaz hélié, qui n'ouvre aucune recherche. Recherches faisables en normal : 30 → 31 sur 49 (LaunchEngineering). Test : chaque atelier se construit en normal. 5 sauvegardes relues à l'identique, 302 tests | Mur suivant : OrbitalExtraction (baies avioniques → hangar d'intégration). Puits de gaz hélié pas fait. Ateliers jamais joués en direct |
| 2026-12-06 | Confort : construction et son | Pipette (A/Q ou clic molette : bâtiment, orientation et recette ; tapis, conduite, module), Ctrl+Z / ⌘Z annule la dernière pose (20 mémorisées, remboursées, même chemin que le démontage), Maj+clic envoie une pile de l'autre côté, glisser au clic droit = la moitié. Son : 12 sons synthétisés par script (5 boucles, 7 ponctuels), mélange selon l'heure, la mer, l'altitude et les machines actives, section « Son » dans les options, captures muettes. 308 tests | ⌘Z, pipette, Maj+clic et son jamais joués en direct ; équilibre des volumes à régler à l'oreille |
| 2026-12-06 | Confort : refonte de l'interface (1/2) | Thème industriel sombre commun (`ui/theme.rs`), échelle automatique selon la fenêtre (conçu pour 1280 × 720), panneaux qui défilent au lieu de déborder, aide sur deux colonnes, options qui gardent leur défilement. Menu de construction : catégories à gauche (1 à 6), tuiles compactes, détail de l'outil survolé (coût et stock). Panneau machine : machine à gauche (état coloré, recette repliable), inventaire à droite. Captures `--window` / `--views`, vues `machine` et `inventaire`. 313 tests | HUD (bandeau de construction, objectif), options en onglets, arbre techno ; puis la nuit |
| 2026-12-08 | Confort : refonte de l'interface (2/2) | `spawn_hints` partagé dans `ui/theme.rs`. HUD : carte d'objectif compacte avec barre d'avancement, pastille sous le réticule, rappel `H aide` discret, toast de sauvegarde, bandeau de construction structuré (titre, coût/stock coloré, statut vert/rouille, pastilles de touches, masqué hors jeu). Options en 4 onglets (1–4, bascules vert/gris, garde de saisie sur l'écran titre). Arbre technologique : légende, 4 états visuels distincts, liens ambre/vert, panneau de détail défilable à droite, sélection initiale sur la prochaine recherche. Carte et pause harmonisées ; HUD de coin et réticule masqués quand un menu ou la pause est ouvert. Captures vérifiées en 1280 × 720. 320 tests | La nuit (éclairage de l'usine) ; ou jouer en direct (pipette, ⌘Z, son, nouvelle UI) |
| 2026-12-09 | Ambiance nocturne et éclairage de l'usine | Lampes de travail sur les poteaux électriques (s'allument automatiquement au crépuscule/nuit si le réseau produit du courant, s'éteignent en panne), lumières locales sans ombres sur les fours/générateurs à combustible actifs (foyer vacillant), extracteurs actifs (cyan) et hubs (balise dorée), estompées au-delà de 65–95 m. Voyants et modules recalibrés la nuit pour éviter la surexposition. Lampe frontale du joueur (`L`, `SpotLight`). Ciel étoilé plus lisible, horizon nocturne accordé à la brume, lune/ambiance légèrement approfondies et lucioles renforcées la nuit. Captures vérifiées (nuit, détail, ciel, crépuscule, jour : 60 FPS). 322 tests | Tester en direct (pipette, ⌘Z, son, nouvelle UI, nuit/lampe `L`) ; puis suite du Chapitre 1 (hangar d'intégration / station de prospection / accumulateurs / répartiteur intelligent) |
| 2026-12-12 | Hall d'intégration + Puits de gaz hélié | `Hangar` (atelier 160 kW, 3 entrées, portique de levage) branché avec ses 18 recettes spatiales (`AvionicsRack`, fusée, table de lancement, socle du Stargate…) : tout le Chapitre 1 est désormais réalisable en mode normal jusqu'à `OrbitalExtraction`. `HeliumWell` (35 kW, 30 Nm³/min de `WellGas` en conduite, raccordé à la raffinerie pour `HeliumGas`) + poches de gaz hélié (`ResourceKind::Helium`, worldgen v7 rétrocompatible v2–v6, placement dédié, rendu turquoise et marqueur sur la carte). 326 tests | Suite dans l'ordre : station de prospection + verrouillage de la carte derrière `Cartography`, puis banc d'accumulateurs, puis plateforme de fusées minières (Aster) |
| 2026-12-12 | Cartographie et prospection | Carte (`M`) verrouillée derrière `Cartography` (`island_map`, toujours ouverte en créatif), avec notification claire quand verrouillée. `SurveyStation` (`src/simulation/survey.rs`, 1 kW en relevé, 0 kW au repos, 200 ticks = 10 s, rayon 60 m lus dans `recipes.json`), progression conservée en cas de coupure, relevés dédupliqués et sauvegardés (`SimWorld.surveyed_deposits`). Carte mise à jour : n'affiche que les gisements relevés en mode normal, prévisualise les cercles de portée des stations posées, infobulles au survol et notification toast à la fin d'un relevé. Modèle 3D radar/parabole. 329 tests | Suite dans l'ordre : banc d'accumulateurs (`AccumulatorBank`, *Régulation du réseau*), puis plateforme de fusées minières (`LaunchPad`, Aster) |
| 2026-12-12 | Régulation du réseau (`AccumulatorBank`) | Banc d'accumulateurs (3 MJ, ±50 kW lus dans `recipes.json`, vide à la pose, joules entiers) dans `src/simulation/energy.rs`. Priorité aux machines, charge sur surplus comptée dans la consommation de combustible des générateurs, décharge sur déficit, zéro transfert entre bancs d'un même réseau. Modèle 3D (3 cellules + barres collectrices), panneau dédié (énergie, flux ±kW, autonomie / temps avant plein, bouton marche/arrêt) et résumé réserve sur la ligne réseau de chaque bâtiment. 331 tests | Suite dans l'ordre : milieu de partie — plateforme de fusées minières (`LaunchPad` + `RocketServicePipe`, Aster) |

---

## 8. Questions ouvertes — à trancher seulement au bon moment

- [ ] Vue FPS ou caméra libre ? → *Proposé :* caméra libre d'abord, marche FPS ensuite avec bascule.
- [ ] Mode créatif ou coûts symboliques ? → *Proposé :* créatif en V0, coûts éventuels avec l'arbre techno V0.1.
- [ ] Valeur du tick de simulation et politique de pause ?
- [x] Règle de partage électrique en cas de surcharge ? → **Retenu :** satisfaction proportionnelle (M3).
- [ ] Portée et orientation des points d'attache des modules ?
- [ ] Placement sur fondations : grille, snap libre, ou mode hybride ? → **À trancher en M2.** *Proposé :* grille de 1 m + rotation 90° + fondation automatique.
- [ ] Quels quotas et quelles distances au point de départ rendent les sources obligatoires de l’île accessibles tout en donnant un intérêt à la prospection ?
- [ ] Taille de carte définitive après premiers tests de déplacement et de performance ?
- [x] Production hors ligne : **aucune** (V0.1). La partie reprend exactement où elle s'était arrêtée.

---

**Principe directeur :** *on ne cherche pas à construire tout Satisfactory ou tout GregTech ; on cherche d'abord à construire une minuscule usine qui fonctionne vraiment, sur un terrain qui donne envie d'explorer.*
