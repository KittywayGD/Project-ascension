# Limites et bugs connus (V0)

> V0.1 : sauvegardes et arbre techno à branches. Les points ci-dessous sont connus et assumés pour l'instant.

## Jeu

| Sujet | Comportement actuel | Contournement / suite |
|---|---|---|
| Sauvegarde | Une partie lancée par `--seed` ou `--demo` sans `--name` n'est pas sauvegardée tant qu'on n'appuie pas sur F5. | Créer le monde depuis l'écran titre, ou ajouter `--name`. |
| Production hors ligne | Rien ne tourne quand le jeu est fermé (choix assumé). | — |
| Démontage | Ce qui ne tient pas dans l'inventaire est perdu (message dans le bandeau). | Faire de la place avant de démonter un coffre plein. |
| Sauvegardes et paliers | Les paliers ont changé avec l'assembleur puis le laminoir : une ancienne partie peut perdre une recherche déjà faite (les bâtiments et modules posés restent). Un assembleur réglé sur le fil de cuivre perd sa recette au chargement (le fil se fait au laminoir). | Livrer ce que demande la recherche ; reprendre le contenu de l'assembleur et lui choisir une autre recette. |
| Kit de départ | Livrer les 50 plaques du kit au hub débloque tout de suite les convoyeurs (mais il ne reste rien pour construire). | À rééquilibrer après une vraie partie. |
| Changement de générateur | Les sauvegardes v2 sont converties avec les anciens gisements de fer et cuivre conservés ; les versions antérieures restent refusées. | — |
| Convoyeurs | Toujours droits ; ils ne vérifient pas s'ils traversent un bâtiment ou un rocher, seulement le relief. | Les tracer à l'écart, ou poser un coffre intermédiaire. |
| Énergie | La végétation ne repousse pas : la biomasse ne sert qu'à démarrer. | Passer à la centrale à charbon. |
| Fondations | Pas de rampe ni d'escalier : on monte sur une dalle en sautant (1 m) ou d'une dalle à sa voisine (marche de 55 cm). Les tapis droits peuvent traverser une dalle. Pas de murs. | Sauter ; garder les tapis au-dessus des dalles. |
| Répartiteur | Pas de filtre par objet : il répartit tout à tour de rôle. | Une ligne par type d'objet. |
| Ports | Un seul convoyeur par entrée et par sortie (l'assembleur a trois entrées). | Répartiteur et fusionneur. |
| Pentes | À pied, on gravit n'importe quelle pente. | Limite de pente à ajouter si gênant. |
| Glisser-déposer | Pas de jet d'objet, pas de quantité au choix (seulement toute la pile, ou la moitié au clic droit). | Maj+clic, boutons « Tout prendre », « Tout ranger », « Déposer du minerai ». |
| Énergie | Pas de stockage (batteries), générateurs sans carburant. | Prévu plus tard. |
| Affichage lointain | Les bâtiments réapparaissent d'un coup à la distance d'affichage (150 m par défaut). | Réglable dans Options → « Distance d'affichage des bâtiments » (75 à 400 m). |
| Visée d'un module | Un module est préféré au bâtiment s'il est touché jusqu'à 1 m derrière l'entrée dans la boîte du bâtiment (approximation). | Viser franchement le toit. |

## Technique

| Sujet | Détail |
|---|---|
| Fermeture | Bevy affiche « Skipped event Destroyed for unknown winit Window Id » en quittant : sans conséquence. |
| Liaison dynamique | `./target/debug/project-ascension` ne démarre pas seul : passer par `cargo dev` (ou `cargo run --release`). |
| Touches F (macOS) | Sur certains claviers Mac, F3 demande Fn+F3. |
| Terrain | Les 64 chunks restent affichés : à 512 m, aucune mesure ne justifie de découper par distance ou de faire du LOD. |
| CI | Le workflow GitHub n'a jamais été exécuté (pas de dépôt distant). |
| Rendu | Limité par la carte graphique, pas par le CPU. Sur Apple M4 en 2560 × 1440, environ 55 à 65 FPS sans vsync avec les réglages par défaut, moins une fois la machine chaude (détail plus bas). En plein écran Retina (2880 × 1864), compter environ 45 % de pixels en plus. Non mesuré sur une machine plus modeste. |
| Mesures | Une fenêtre masquée, sur un autre bureau ou un écran éteint n'est pas dessinée par macOS : captures noires et FPS sans valeur. `--bench` le signale (« Capture noire ») et rend en continu même sans focus. |
| Captures | `--screenshot` bascule la partie en jeu et capture la souris quelques secondes. |

## Performances mesurées (MacBook, Apple M4, profil dev)

| Mesure | Valeur |
|---|---|
| Génération du monde 512 m (relief, rochers, gisements) | ≈ 10 ms |
| Maillage des 64 chunks | ≈ 20 ms |
| Génération de l'île de 8 km (relief, rochers, gisements, plantes) | ≈ 1,4 s |
| Premier maillage de l'île (256 tuiles à niveaux de détail) | ≈ 120 ms |
| Images par seconde sur l'île, au sol près de l'usine de démo | ≈ 60 FPS (vsync) |
| Images par seconde en vue aérienne lointaine (capture « paysage ») | ≈ 30 FPS |
| Tick de simulation, 1 000 bâtiments + 250 convoyeurs | ≈ 38 µs (0,08 % d'un cœur à 20 Hz) |
| Pose de ces 1 000 bâtiments (recalculs du réseau compris) | ≈ 165 ms |

### Cibles de performance (validées le 2026-11-26)

| Palier | Écran | Réglages | Matériel de référence |
|---|---|---|---|
| Minimum | 1080p, 60 FPS | Moyens | GTX 1650 ou puce graphique intégrée récente |
| Recommandé | 1440p, 60 FPS | Tous les effets | RTX 3060 ou Apple M4 |

Une optimisation vaut pour toutes les plateformes : elle se règle sur ce qui se mesure (résolution, densité de pixels), jamais sur le système, et ne doit dégrader ni Mac ni PC. Le soleil bougera et la météo viendra : pas d'ombres ni d'éclairage précalculés pour un soleil fixe.

### Coût du rendu (build release, 2560 × 1440, vsync coupé, `--bench`)

Moyenne des 17 vues de `--seed 42 --demo --screenshot … --bench`. Chaque ligne compare à une référence prise dans la même série : sans ventilateur, le M4 chauffe et la même scène passe de 15,5 à 18 ms en cinq minutes de mesure.

| Réglage changé | Image moyenne | Gain |
|---|---|---|
| Référence (ombres hautes, MSAA ×4, halo) | 18 à 20 ms (≈ 50 FPS) | — |
| Ombres désactivées | 12,9 ms | ≈ 5 ms |
| Ombres basses (2 cascades, 1024 px) | 16,1 ms | ≈ 2 ms |
| Filtrage des ombres matériel 2 × 2 au lieu de gaussien | 19,2 ms | ≈ 1 ms |
| Sans MSAA | 16,0 ms | ≈ 3 ms |
| Sans MSAA et filtrage 2 × 2 | 15,0 ms | ≈ 5 ms |
| Sans halo lumineux | 17,3 ms | ≈ 0,5 ms |
| Sans lumière d'environnement du ciel | 17,6 ms | ≈ 1,5 ms |
| Sans atmosphère (ciel noir, essai seulement) | 15,2 ms | ≈ 4 ms |
| Sans ombres, sans anticrénelage, sans halo | 8,7 ms | ≈ 8 ms |
| Idem, vue 3D à 50 % | 6,1 ms (≈ 165 FPS) | ≈ 10 ms |
| Vue 3D à 67 % / 50 % (réglages par défaut sinon) | | ≈ 3 ms / ≈ 6 ms |
| FXAA au lieu de MSAA ×4 | | ≈ 3 ms |
| Sans brins d'herbe (270 000 triangles en moins) | | ≈ 0,3 ms |
| Sans petit décor, sans arbres, sans rochers, terrain sans ombre portée, herbe sans ombre reçue | | sous le bruit de mesure |

Les ombres et l'anticrénelage pèsent à eux deux la moitié d'une image ; la géométrie (herbe, arbres, rochers) ne pèse presque rien. D'où les réglages « Résolution de la vue 3D » (50, 67, 75 ou 100 %, l'interface reste en pleine résolution), « Anticrénelage » (MSAA ×4, FXAA ou aucun) et le filtrage 2 × 2 des ombres basses. Le CPU reste sous un cœur : la simulation et l'ECS ne pèsent presque rien.

Le test de charge se relance avec `cargo test --features dev stress -- --ignored --nocapture`. En jeu, l'overlay F3 affiche le coût d'un tick et la charge CPU.

## Faible FPS et pause

- La simulation avance par **ticks fixes** (20 Hz) : à faible FPS, Bevy rattrape les ticks manqués, et le résultat ne dépend que du nombre de ticks (test `result_depends_only_on_the_number_of_ticks`).
- La **pause** (Échap) fige tout ; un **menu ouvert** fige le joueur mais pas l'usine.
- Le déplacement du joueur limite le pas de temps à 0,1 s : après un gros ralentissement, il ne « téléporte » pas.
