# Génération du monde

> État : **M2 + biomes** — `WORLDGEN_VERSION = 6` (v1 : relief + rochers ; v2 : ajout du fer et du cuivre ; v3 : ajout de l'or, de la pierre, du charbon, du pétrole et de l'uranium ; v4 : charbon côtier et végétation ; v5 : biomes dans les nouveaux mondes de 8 km ; v6 : minerais du catalogue).

## Garantie

**Même seed + même `WorldGenConfig` + même `WORLDGEN_VERSION` → même heightmap, au bit près.**

Le test `reference_seed_checksum` (`src/world/generation.rs`) fige l'empreinte de la seed 42 sur la carte de 512 m, et `reference_island_checksum` celle d'une île réduite (1 km) qui passe par le même code que l'île de 8 km ; `reference_biome_island_checksum` fait de même avec les biomes.
S'il casse, le relief a changé : vérifier que c'est voulu, **incrémenter `WORLDGEN_VERSION`**, puis mettre à jour la valeur de référence.

L'empreinte de la heightmap est aussi affichée dans les logs au lancement, ce qui permet de comparer deux exécutions.

## Tailles de carte

| Taille | Quand | Paramètres |
|---|---|---|
| **8192 m** (île à biomes) | Tout nouveau monde (écran titre, ligne de commande par défaut) | `WorldGenConfig::biome_island` |
| **8192 m** (île sans biomes) | Parties de 8 km créées avant la v5 | `WorldGenConfig::island`, inchangé |
| **512 m** | Parties créées avant l'île, et `--size 512` pour des essais rapides | `WorldGenConfig::default`, inchangé depuis la v1 |

Seules la taille (`world_size_m`) et la présence de biomes (`biomes`) sont sauvegardées : `WorldGenConfig::saved` redonne toujours les mêmes paramètres. Une sauvegarde sans `biomes` n'en a pas : elle garde exactement son île. Une sauvegarde sans taille est une carte de 512 m, régénérée à l'identique. Modifier `island` change toutes les îles existantes : il faut alors incrémenter `WORLDGEN_VERSION`.

L'île ajoute deux réglages, désactivés sur la carte de 512 m :

- **Relief continental** : deux octaves de bruit à 2,4 km et 1,2 km (bruit et décalage à part, pour ne pas toucher aux tirages des octaves), qui font les massifs, les grandes plaines et les baies.
- **Côte circulaire** : la terre s'efface vers le cercle inscrit dans la carte, sur une bande de 22 % du côté. Le calcul se fait sur les carrés des distances, sans racine.

Avec ses collines de 640 m et 6 octaves (détails jusqu'à 20 m), l'île fait environ 40 % de terres (~27 km²), avec des lacs, des sommets au-delà de 100 m et quelques îlots. Aperçus vus du dessus (avec les biomes et leurs parts) : `ASCENSION_PREVIEW_DIR=dossier cargo test --release preview_islands -- --ignored --nocapture`.

## Pipeline

1. **Bruit** (`noise.rs`) : Perlin 2D maison, permutation mélangée par SplitMix64 à partir de la seed.
2. **fBm** : 5 octaves (longueur d'onde de base 256 m, persistance 0,5, lacunarité 2), avec un décalage aléatoire par octave. La somme est normalisée dans [-1, 1], puis décalée de `land_bias`.
3. **Côtes** : sur les `coast_width_m` derniers mètres, l'élévation glisse (smoothstep) vers `border_elevation`. Le bord de la carte est donc toujours sous la mer, ce qui forme la frontière naturelle du monde.
4. **Courbe** : `h = e·|e| · max_height_m`. Les plaines restent douces et les reliefs plus marqués ; la courbe est symétrique sous la mer.
5. **Échantillonnage** : une grille de `(size/cell + 1)²` points, centrée sur l'origine, avec la mer à y = 0.

La heightmap est calculée sur plusieurs cœurs : chaque échantillon ne dépend que de sa position, donc le découpage ne change rien au résultat. Mesures (Apple M4) pour une île de 8 km, soit 67 millions d'échantillons (268 Mo) : relief 0,6 s, rochers 10 ms (~25 000), gisements 0,2 s (~2 560), plantes 50 ms (~110 000) en release ; 1,4 s au total en profil dev. `cargo test --release island_generation -- --ignored --nocapture` refait la mesure.

## Biomes (v5)

`src/world/biome.rs`, en Rust pur. Cinq biomes, chacun avec son relief, son sol, son herbe, ses plantes, ses rochers et ses ressources :

| Biome | Relief | Plantes | Ressource exclusive |
|---|---|---|---|
| **Prairie** (départ) | collines douces | bosquets de feuillus, buissons | — (calcaire) |
| **Forêt** | vallons courts | grands feuillus et conifères, dense | **magnésite** (charbon, calcaire, quartz) |
| **Badlands** | plateaux en gradins de 11 m, buttes, strates | cactus, broussailles, arbres morts | **or, bauxite, sel gemme** |
| **Marais** | plat à fleur d'eau, étangs et mares de 90 cm au plus | saules, roseaux, arbres morts | **pétrole** (argile) |
| **Montagnes** | crêtes jusqu'à ~230 m, neige vers 110 m | conifères (enneigés dès 88 m) | **uranium, cassitérite, graphite** (quartz) |

- **Climat** : température et humidité, deux pentes perpendiculaires qui traversent l'île (direction et sens tirés de la seed) plus du bruit. Les pentes garantissent que les cinq biomes existent sur toutes les îles ; le bruit rend les frontières naturelles. Chaque biome est un point de l'espace (température, humidité) et un lieu appartient au plus proche. Le centre est sans bruit, donc toujours en prairie, et relevé pour être toujours émergé.
- **Poids** : `BiomeWeights` donne la part de chaque biome, avec ~250 m de fondu de part et d'autre d'une frontière. Relief et couleurs sont mélangés selon les poids ; les plantes et l'herbe tirent leur biome au sort selon ces poids, donc les végétations se mélangent peu à peu.
- **Relief** : `shape` change l'élévation avant la côte (qui garde ses baies), `carve` ajoute ensuite vallons, crêtes, gradins et mares. Le climat est échantillonné tous les 8 m puis interpolé.
- **Parts mesurées** (6 seeds, 8 km) : ~45 % de terres, dont prairie 11 à 22 %, forêt 17 à 23 %, badlands 20 à 27 %, marais 10 à 19 %, montagnes 21 à 29 %. Un test exige au moins 4 % de chaque sur 12 seeds.
- **Coût** (release, Apple M4) : relief 1,05 s au lieu de 0,6 s ; total ~1,2 s.
- **Outils** : le biome est affiché en F3 et au survol de la carte (M). En debug, `/biome` donne le biome actuel et `/biome marais` téléporte au plus proche. `--screenshot` prend deux vues de chaque biome.

## Index spatial

`src/world/spatial.rs` range rochers, plantes et gisements par cases de 64 m. Collisions, visée, pose d'un bâtiment et règles de placement de la génération n'interrogent que les cases proches. Les requêtes rendent un sur-ensemble, filtré par la distance exacte : les résultats sont identiques à un parcours complet, ce que confirment les tests de référence de la carte de 512 m.

## Gisements

- **Nombre** : sur l'île, les quantités visées et les essais sont multipliés par `area_scale` = (côté / 512)² / 4, soit ×64. La densité est 4 fois plus faible qu'avant : la prospection doit avoir un intérêt. La carte de 512 m garde ses chiffres.
- **Monde à biomes (v5, `generate_biomes`)** : fer, cuivre, pierre et charbon partout, plus ou moins selon le biome ; or, pétrole et uranium seulement au cœur du leur (poids ≥ 0,7). Cibles : 512 fer, 384 cuivre, 384 pierre, 384 charbon, 128 or, 128 pétrole, 64 uranium. Près du point d'apparition : fer à moins de 64 m, puis cuivre, pierre et charbon posés au plus près (au-delà de 40, 60 et 80 m). Les règles de sol dépendent du biome (marais dès 0,6 m, montagnes jusqu'à 160 m et 1,4 m de dénivelé).
- **Minerais du catalogue (v6, `add_catalog_ores`)** : les 8 minerais de `recipes.json` extraits sur l'île, ajoutés **après** tous les autres gisements, dans tous les mondes, à plus de 80 m du point d'apparition (30 m en dernier recours sur une petite carte pleine). Monde à biomes de 8 km : 192 quartz (montagnes, forêt), 192 calcaire (prairie, forêt), 192 argile (marais, berges de prairie et de forêt), 128 bauxite et 128 sel gemme (badlands), 64 cassitérite et 64 graphite (montagnes), 128 magnésite (forêt). Monde sans biomes : 64 de chaque (1 sur 512 m), partout.
- Ces gisements tardifs ne comptent pas dans le placement des plantes : aucune ne change d'identifiant, celles qui pousseraient dessus sont seulement absentes du monde. Des tests vérifient que gisements et plantes existants sont identiques avec et sans eux.
- Les points suivants concernent les mondes sans biomes.
- Les gisements de fer et de cuivre gardent leur génération et leurs identifiants historiques. Les cinq nouvelles ressources utilisent un flux aléatoire séparé et sont ajoutées après les dépôts existants.
- Les sauvegardes v2 restent compatibles : terrain, rochers, fer, cuivre et gisement de départ gardent leurs positions. Les cartes v3 ajoutent les autres matières premières sans déplacer ces identifiants.
- **Charbon côtier (v4)** : 3 gisements de charbon ajoutés après tous les autres, sur un sol bas (≤ 6 m) avec de l'eau d'au moins 50 cm de fond à moins de 14 m, pour la centrale à charbon. Le premier est le site côtier le plus proche du point d'apparition (spirale déterministe). Un test le vérifie sur 16 cartes.

## Herbe (visuelle)

- `src/world/grass.rs` : des touffes low-poly de 5 brins, sur une grille perturbée de 50 cm, affichées jusqu'à ~70 m du joueur. Chaque case de 16 m est **un seul maillage** (une quarantaine d'entités en tout), sans ombre portée.
- Densité : nulle sur la plage (< 1,2 m), sous l'eau et sur les pentes rocheuses, plus faible en altitude, modulée par des taches de ~11 m. Pas d'herbe sur les bâtiments, les rochers ni les gisements. Poser ou démonter un bâtiment reconstruit les cases sur place, sans clignotement.
- Ce n'est **pas** de la génération : le placement dépend de la seed et de la case, mais peut changer sans toucher à `WORLDGEN_VERSION` ni aux sauvegardes. On traverse l'herbe, elle ne se récolte pas.

## Végétation (v4)

- Arbres (ronds ou coniques) et buissons, dans `src/world/vegetation.rs`, tirés **après** le relief, les rochers et les gisements avec leur propre graine : ils ne déplacent rien d'autre.
- Grille de cases de 7 m, une plante au plus par case, 6 tirages par case toujours consommés. Un bruit de Perlin à grande échelle (90 m) fait des **forêts** (75 % des cases) et des **prairies** (10 %). Une couronne de 14 à 55 m autour du point d'apparition est boisée à 60 % au moins : de quoi démarrer à la biomasse. Pas de plante sur la plage, les sommets, les pentes fortes, ni près d'un gisement ou d'un rocher.
- **Récolte** au clic gauche : un arbre donne 10 biomasses, un buisson 4. Les plantes ne repoussent pas. L'état sauvegardé est l'ensemble des `PlantId` récoltés.
- Les troncs bloquent le joueur ; on traverse les buissons. Toute plante bloque la pose d'un bâtiment.

## Pourquoi un bruit maison plutôt qu'une crate

Une mise à jour de crate peut changer le relief d'une seed sans prévenir. Le code est ici court (≈ 60 lignes) et figé avec le projet.

**Règle :** dans `noise.rs` et `generation.rs`, n'utiliser que des opérations IEEE exactes (`+ - * /`, `floor`, comparaisons) et des polynômes. Pas de `sin`, `cos`, `exp`, `powf`, `sqrt` dans le calcul des hauteurs : leur résultat peut varier d'une plateforme ou d'une libm à l'autre.

## Terrain affiché et sol du joueur

- Le terrain est un **quadtree de tuiles** (`terrain.rs`) : une tuile de niveau L couvre 64 × 2^L cellules et prend un échantillon sur 2^L. Une tuile se découpe en quatre quand le joueur est à moins de 2 fois son côté : pleine résolution jusqu'à ~250 m, un sommet tous les 2 m jusqu'à ~500 m, tous les 4 m jusqu'à ~1 km, etc. Environ 250 tuiles couvrent l'île entière.
- Les tuiles sont reconstruites quand le joueur change de case de 16 m, dans une limite de 6 ms par image. Les anciennes restent affichées tant que les nouvelles ne sont pas toutes prêtes : le sol ne se troue jamais.
- Toutes les tuiles lisent la même heightmap. Deux tuiles de même niveau ont des bords identiques (test `neighbouring_chunks_share_identical_border_vertices`). Entre une tuile fine et une grossière, une **jupe** descend le long des bords et cache la fente. Les normales sont calculées à l'échelle de la tuile.
- **Décor** : rochers, plantes et pépites de gisement ne sont créés que dans les cases de 64 m proches du joueur, dans un rayon de 3 fois la distance d'affichage des bâtiments (450 m par défaut, entre 300 et 900 m). Au plus 6 cases sont créées par image ; elles sont retirées 64 m plus loin.
- Chaque cellule est coupée selon la diagonale (i, j) → (i+1, j+1). `HeightField::height_at` interpole **sur ces mêmes triangles** : le joueur marche exactement sur la surface affichée, sans moteur physique.
- Les couleurs de sommets dépendent de l'altitude (fond marin, sable, herbe) et de la pente (roche au-delà d'environ 30°).

## Rochers destructibles

- Ce sont des **objets distincts du terrain** (`src/world/rocks.rs`) : en détruire un ne touche jamais la heightmap ni les chunks.
- **Placement** : une grille de cases de 16 m, avec au plus un rocher par case (probabilité 30 %), sur la terre ferme (≥ 1 m), sur pente douce et à plus de 8 m du point d'apparition. Chaque case consomme toujours 6 tirages aléatoires : changer une règle de rejet ne déplace pas les rochers des autres cases.
- Le placement fait partie de la génération : il suit les mêmes règles de déterminisme et le test `reference_seed_rocks` le fige. Les collisions et la visée sont du gameplay ; elles peuvent utiliser `sqrt`.
- **Identifiants** : `RockId` = rang dans l'ordre de génération, donc stable pour une seed et une version données. L'état à sauvegarder (V0.1) est l'ensemble `destroyed` des identifiants détruits.
- **Forme** : un ellipsoïde de révolution (rayon 0,5 à 2 m), enfoncé d'un quart de sa hauteur. La visée est un lancer de rayon exact sur cet ellipsoïde ; la collision traite le rocher comme un cylindre. On enjambe un rocher qui dépasse les pieds de moins de 55 cm, sinon il repousse.

## Limites connues (à traiter plus tard)

- Au-delà du rayon du décor, on voit le relief sans arbres ni rochers (visible depuis les hauteurs). L'herbe s'arrête nettement à ~70 m, ce qui se voit sur les collines en face.
- Les basses plaines (0 à 3 m) des mondes **sans biomes** restent peintes en sable ; dans les mondes à biomes, l'herbe commence à ~0,5 m.
- Les biomes n'ont pas d'effet sur le joueur ni sur les machines, ni de météo propre. Les gisements sont décrits dans [`simulation.md`](simulation.md).
- ~~La visée ne tient pas compte du relief~~ : depuis M2, la visée prend le plus proche entre le terrain, les rochers et les bâtiments.
- À pied, on gravit n'importe quelle pente. Une limite de pente sera ajoutée si besoin.
