# Style visuel — passe de lisibilité (M7)

> But : que le jeu se **comprenne au premier coup d'œil**, pas qu'il soit beau.
> Le vrai travail artistique (modèles, textures, shaders, sons) est reporté après la V0.1 :
> on ne modélise pas une machine dont la forme ou le rôle peut encore changer.

## Couleurs par famille

| Famille | Bâtiments | Couleur | Signe distinctif |
|---|---|---|---|
| Extraction | Extracteur | Orange | Tour laser à l'avant ; faisceau cyan et halo qui tourne quand il extrait |
| Énergie | Générateur, poteau | Violet | Tambour argenté couché ; isolateur violet en haut du poteau |
| Transformation | Four, laminoir, assembleur, broyeur | Brique | Four : gueule à grille qui flambe quand il fond, cheminée qui fume, volant d'inertie. Assembleur : socle bas, portique d'acier et tête de presse, trois entrées à l'arrière. Laminoir : socle bas, deux montants et deux cylindres argentés. Broyeur : trémie d'acier à l'arrière, volant sur le côté (primitives Bevy pour l'instant) |
| Logistique | Coffre, convoyeur | Bois / acier sombre | Tapis avec rails et flèches jaunes (sens de déplacement) |
| Livraison | Hub | Blanc et or | Colonne, anneau doré et balise |

Ces couleurs ne doivent pas servir à autre chose : un futur bâtiment d'une famille reprend sa couleur.

## Signaux (réservés, à ne pas réutiliser comme décor)

| Signal | Sens |
|---|---|
| Bloc **bleu** | Entrée d'un bâtiment |
| Bloc **jaune** | Sortie d'un bâtiment |
| Voyant **vert** | Actif |
| Voyant **orange** | En attente d'entrée ou sortie pleine |
| Voyant **rouge clignotant** | Sans énergie |
| Voyant **gris** | Éteint |
| Fantôme **vert / rouge** | Pose possible / impossible |
| Modules **cyan / vert** | Vitesse / efficacité ; pastille allumée quand la machine travaille |

## Rendu

- **Éclairage physique** (`src/world/sky.rs`) : soleil à ~130 000 lux, 38° au-dessus de l'horizon, caméra exposée à EV100 13, tonemapping TonyMcMapface.
- **Ciel** : atmosphère de Bevy (diffusion de Rayleigh / Mie), qui éclaire aussi la scène (`AtmosphereEnvironmentMapLight`).
- **Émissions** : toujours multipliées par `GLOW` (×12), sinon elles disparaissent sous l'exposition « plein soleil ». Un bloom discret les fait briller.
- **Brume** légère (visibilité 2,6 km) pour la profondeur ; la mer fait 30 km de côté pour ne jamais découper l'horizon.
- **Terrain** : herbe jusqu'à ~25° de pente (taches sèches ou grasses selon un bruit lent), terre de 25 à 37°, roche nette au-delà de ~40°. Purement visuel : ne change ni le relief ni son empreinte.
- **Biomes** : chaque biome a sa palette de sol (`terrain.rs`, aussi utilisée par la carte), d'herbe, de roche et de feuillage. Plantes toujours en primitives Bevy assemblées : houppiers de trois boules, conifères à trois étages, dégradé du dessous à l'ombre vers le sommet au soleil (couleurs de sommets), quelques arbres dorés ou roux.
- **Ambiance par biome** (`mood.rs`) : brume, teinte du soleil, lumière d'ambiance, saturation et balance des blancs, mélangées selon les poids des biomes puis suivies en ~2 s. Soleil à 29° (38° sans biomes). La chaleur vient des ombres, des palettes et de la brume ; la balance des blancs reste presque neutre (≤ 0,002), sinon le ciel grisonne et les verts virent au jaune. Même raison pour la teinte du soleil, qui colore aussi l'atmosphère.
- **Particules** (`mood.rs`) : 90 au plus autour du joueur, pollen, lucioles, poussière ou flocons selon le biome.
- **Petit décor** (`decor.rs`) : fleurs par massifs, fougères, champignons, feuilles mortes, cailloux, quenouilles, nénuphars, ajoutés au maillage des cases d'herbe (aucune entité de plus). Comme l'herbe : ni collision, ni récolte, ni sauvegarde.
- Les mondes **sans biomes** gardent exactement leur ambiance et leurs arbres d'origine (cactus, roseaux et arbres morts n'y existent pas).
- **Police** : Fira Sans (OFL, `assets/fonts/`), embarquée dans le binaire. La police par défaut de Bevy ne contient que l'ASCII et n'affiche pas les accents.

## Interface

Thème « industriel sombre », dans `src/ui/theme.rs` : panneaux anthracite presque opaques
au haut souligné d'ambre, coins nets (3 px), ambre pour la sélection et les valeurs, vert
pour « en marche », rouille pour « verrouillé ». Quatre tailles de texte (18, 15, 14, 12).

- Les écrans sont conçus pour tenir en **1280 × 720** (fenêtre par défaut) à l'échelle 1.
  Plus grand, l'interface grossit moitié moins vite que la fenêtre (1920 × 1080 → ×1,25) ;
  plus petit, elle réduit jusqu'à ×0,85. Le réglage « Taille de l'interface » multiplie.
- Un panneau trop haut défile (`Scrollable` : la molette fait défiler ce qui est sous la
  souris) au lieu de sortir de l'écran.
- Les touches se montrent en pastilles (`spawn_hints`) plutôt qu'en phrases.
- Vérifier : `--window 1280x720 --views machine,construction,options`.

## Modèles 3D (Blender)

Modèles faits : extracteur, four et porte des étoiles (décor de l'usine vitrine). Les autres bâtiments restent en primitives Bevy pour l'instant.

- **Sources** dans `art/<bâtiment>/` : le `.blend` et le script qui l'a généré (`build_<bâtiment>.py`, outils communs dans `art/blender_kit.py`). **Export** en `.glb` dans `assets/models/`, embarqué dans le binaire par `building/mod.rs` (`EMBEDDED_MODELS`, chargé via `embedded://models/…`) : un nouveau modèle s'ajoute à cette liste, sinon la build release ne le trouve pas. Lancer un script : `Blender -b --factory-startup --python art/furnace/build_furnace.py` ; `MODEL_PREVIEW_DIR=<dossier>` rend en plus un aperçu de chaque animation.
- **Repères Blender** : emprise centrée sur l'origine, sol à z = 0 (la fondation est dessinée par le jeu), **façade côté sortie vers -Y**. Le jeu tourne la scène de 180° pour la mettre vers -Z.
- **Ce que le code garde** : voyant d'état, bloc de sortie jaune, modules, fondation. Le modèle ne les dessine pas ; il laisse leur place libre (toit plat à 1,40 m pour les modules). Les pièces `Plain` de `setup_assets` ne servent plus qu'au fantôme de pose et doivent suivre la silhouette du modèle.
- **Deux animations**, chacune une piste NLA du même nom sur tous les objets animés, exportées dans cet ordre (vérifié par un test) :
  - `Idle` : pose fixe, lueurs éteintes (échelle ~0), quand la machine est arrêtée, sans courant ou en attente ;
  - `Working` : boucle (2 s) jouée tant que la machine est `Active`, avec un fondu de 0,3 s.
- **Export glTF** : mode *NLA Tracks*, *Apply Modifiers*, sans caméras ni lumières, objets visibles seulement (la collection « Studio » sert aux aperçus). Décocher l'optimisation de taille des animations et garder *Keep Animation: Object*, sinon `Idle` (constante) disparaît.
- **Émissions** : force 10 à 60 dans Blender (extension `KHR_materials_emissive_strength`), du même ordre que les voyants × `GLOW`.
- **Animations** : uniquement des transformations d'objets (position, rotation, échelle). Pour allumer une lueur, on anime l'échelle d'un objet émissif.
- **Pièces fixes fusionnées** : `kit.merge_static(anim)` réunit, avant l'export, les pièces non animées par matériau (sous chaque objet animé). La porte passe ainsi de ~400 objets à 81 maillages.
- **Porte des étoiles** (`art/stargate/build_stargate.py`) : exception aux deux animations. Un seul clip, `Sequence`, non bouclé, que `stargate.rs` met en pause et cale sur `GateClock` (F4, visite, captures à instant fixe). Les instants de la séquence (`FIRST_S`, `STEP_S`…) sont recopiés dans le script ; un test vérifie que le clip dure `SEQUENCE_S`. Le modèle commence sur la dalle et ne se tourne pas (son -Y Blender devient l'avant de la porte). Socle, dalle, horizon et jet restent dans le code : l'horizon est un shader WESL (`assets/shaders/stargate_horizon.wesl`, embarqué). En Bevy 0.20, seul le WESL résout `constants::MATERIAL_BIND_GROUP` : un `.wgsl` est passé tel quel.

## Juger un changement visuel

```bash
cargo dev -- --seed 42 --demo --screenshot screenshots/vue.png
```

Le jeu prend ses vues fixes (usine, détail, paysage, carte, menus, puis chaque biome) avec les FPS de chaque vue dans les logs, puis quitte. Ajouter `--bench` (en `--release`) pour une mesure de performance fiable ; une capture noire signale une fenêtre masquée. En jeu, **F12** enregistre une capture dans `screenshots/`.
