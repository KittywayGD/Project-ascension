# Project Ascension — V0.2 « Genesis »

**Feuille de route proposée le 17 décembre 2026 · Préparation de la première alpha fermée**

Depuis une crête, le joueur repère une forêt au pied de la montagne et les cheminées de son usine. Au sol, il suit les bobines de cuivre jusqu’à un assembleur immobile. Il reconnaît la pièce manquante dans la recette, retrouve sa chaîne de fabrication et relance la ligne. Il reste un moment pour regarder les bras travailler.

**C’est le test de Genesis.** L’île donne envie d’explorer, l’usine donne envie de construire et le joueur comprend ce qu’il voit. Un même objet garde son identité sur le tapis, dans la main, dans une recette et sur l’arbre de recherche.

## 1. Périmètre et état du projet

Les cases ci-dessous suivent les travaux proposés. Le [journal de développement](TODO.md#7-journal-de-bord) et le code permettent de vérifier l’existant. Les nombres de recettes décrivent le **catalogue prévu**, sans garantir que chaque étape soit jouable. Les budgets et distances proposés restent à mesurer.

| Domaine | Point de départ | Décision proposée |
|---|---|---|
| Industrie | Simulation Rust à 20 Hz, indépendante du rendu Bevy, usines actives hors champ, gisements infinis à débit limité | Conserver ces propriétés. Les optimisations graphiques ne changent jamais la production. |
| Progression | Cinq chapitres définis dans les [recettes](../assets/data/recipes.json) et les [technologies](../assets/data/technologies.json). Le journal annonce le chapitre 1 jusqu’à Extraction orbitale. | Prouver ce parcours en mode normal avant de poursuivre les destinations. |
| Machines | Extracteur et four en GLB, porte animée pour la vitrine. Plusieurs bâtiments sont assemblés avec des primitives. | Donner à chaque fonction une silhouette et un mouvement reconnaissables. |
| Transport | Maillage commun, matériau choisi par objet dans [le rendu des bâtiments](../src/building/mod.rs) | Choisir le maillage **et** le matériau en conservant la réutilisation des entités. |
| Interface | Les noms et couleurs portent l’essentiel de l’identification. Des débits sont déjà visibles par machine. | Partager les visuels entre inventaire, construction et recherche, puis agréger les débits. |
| Île | Carte de 8 × 8 km, biomes, terrain à niveaux de détail, décor de proximité, cycle jour/nuit | Prolonger la couverture végétale jusqu’à l’horizon sans simuler des arbres lointains. |

**Ordre de travail.** Finir une petite scène de référence, généraliser son procédé au chapitre 1, vérifier le paysage et les performances, puis ouvrir l’alpha. Les essais internes commencent dès la première scène. La première mission vers Aster vient ensuite.

**À conserver pour plus tard.** Trains, drones, véhicules libres, multijoueur, serveurs dédiés, terrain déformable et modding public restent hors du périmètre de Genesis. Le découplage de la simulation laisse ouvertes les options de calcul sur plusieurs mondes, d’accélération du temps et de tests sans affichage.

## 2. La première scène à produire

Choisir une sauvegarde reproductible sur la graine 42. Construire une ligne de cuivre entre une lisière et un point haut. Garder la même heure, la même caméra et les mêmes réglages pour les comparaisons.

- [ ] Capturer l’existant au sol, depuis la crête et dans l’inventaire. Filmer dix secondes de convoyeur en marche.
- [ ] Suivre le cuivre de l’extracteur au four, du four au laminoir, puis jusqu’au coffre. Représenter minerai, plaques et fil par trois formes distinctes.
- [ ] Terminer le laminoir, ses rouleaux et ses états. Utiliser l’extracteur et le four existants comme références de taille et de finition.
- [ ] Générer les icônes de ces objets et bâtiments. Les intégrer aux cases, au curseur, aux recettes, au menu de construction et à la recherche.
- [ ] Créer une lisière, un groupe de rochers et une forêt distante visibles depuis la même ligne.
- [ ] Provoquer une panne, manquer de minerai, remplir le coffre, puis rétablir la production. Comparer les signaux de près et à distance.
- [ ] Sauvegarder, recharger et vérifier les stocks, l’état de la ligne et la végétation récoltée.

**Critère de passage.** Une personne qui découvre le jeu retrouve la bobine dans l’inventaire, reconnaît le laminoir dans le menu et explique pourquoi la ligne s’est arrêtée. Si deux formes se confondent, les corriger avant d’exporter des centaines de variantes.

## 3. Direction artistique

### Une industrie semi-stylisée dans une nature luxuriante

Privilégier les volumes simples, les arêtes adoucies, les surfaces métalliques lisibles et les détails mécaniques placés là où ils expliquent une fonction. La peinture de famille occupe des panneaux choisis. L’acier, la fonte, le caoutchouc et le verre donnent une échelle commune. L’usine gagne progressivement du terrain sur la végétation.

Références de conception à interpréter avec des formes originales.

| Référence | Ce qu’on étudie |
|---|---|
| Satisfactory | Échelle humaine, circulation et plaisir de regarder une machine fonctionner |
| Astroneer | Silhouettes et couleurs identifiables de loin |
| The Planet Crafter | Atmosphère d’un monde étranger |
| Dyson Sphere Program | Lisibilité de grands réseaux en mouvement |
| Timberborn | Intégration des constructions dans le paysage |
| Subnautica | Reconnaissance immédiate du biome par sa flore et sa lumière |

Reprendre les conventions du [guide visuel](visual-style.md). Orange pour l’extraction, violet pour l’énergie, brique pour la transformation, bois et acier sombre pour la logistique, blanc et or pour le hub. Distinguer une couleur de carrosserie d’un signal lumineux par sa forme et sa position.

| Signal | Couleur réservée | Indice complémentaire proposé |
|---|---|---|
| Entrée / sortie solide | Bleu / jaune | Flèche orientée et encadrement du port |
| Production | Vert | Mouvement de l’outil et progression du lot |
| Matière manquante / sortie pleine | Orange | Indicateur côté port concerné et cause écrite dans le panneau |
| Alimentation absente | Rouge clignotant | Outil immobilisé et pictogramme électrique |
| Arrêt volontaire | Gris | Poste au repos, commande d’arrêt visible |

- [ ] Vérifier chaque silhouette à hauteur de joueur, en vue de dessus, de nuit et en niveaux de gris.
- [ ] Conserver le sens des ports sur le fantôme de placement, le modèle final et les aperçus. Respecter les conventions propres aux fluides.
- [ ] Réserver les effets lumineux intenses aux actions importantes. Une ligne entière doit rester confortable à observer la nuit.

## 4. Produire les modèles et les icônes ensemble

Étendre [blender_kit.py](../art/blender_kit.py). Un modèle source donne un GLB pour le monde et une image transparente pour toutes les interfaces. L’image est calculée lors de la production des assets. Ouvrir un inventaire ne doit démarrer aucun rendu 3D supplémentaire.

### Procédé reproductible

1. **Recenser.** Exporter les identifiants stables, le chapitre d’apparition, la famille, les variantes, les usages et l’état de validation. Séparer les espaces de noms des objets, bâtiments, recettes et recherches.
2. **Modéliser.** Mutualiser les pièces et matériaux. Pour les machines, respecter le sol à Z = 0, l’origine centrée, la sortie vers −Y et les pistes d’animation `Idle` puis `Working` du kit. Vérifier emprise, sockets et points de raccordement dans Bevy.
3. **Exporter.** Produire un GLB optimisé et ses niveaux de détail utiles. Garder une échelle cohérente entre objets transportés. Vérifier qu’aucun ne traverse le tapis ou ses voisins.
4. **Photographier.** Utiliser une caméra orthographique trois quarts, une lumière studio commune, un fond transparent et une marge constante. Proposer un master de 512 px, puis contrôler la lecture à 32, 48 et 64 px. Ajuster l’angle par famille si une pièce devient invisible de profil.
5. **Distribuer.** Associer identifiant, maillage, matériau et icône dans un registre visuel indépendant de la sauvegarde. Réutiliser les ressources chargées. Regrouper les petites images en atlas si les mesures le justifient.
6. **Contrôler.** Générer une planche contact par famille et une liste des références manquantes. En développement, afficher un substitut explicite et journaliser l’identifiant une seule fois. Vérifier le lancement d’une version distribuée hors du dépôt.

### Bibliothèque d’objets

Commencer par les familles les plus manipulées. Une quarantaine de familles paramétrables constitue une hypothèse de départ à réviser après inventaire. Donner une forme dédiée aux objets qui marquent une étape technologique.

| Famille | Forme principale | Variante lisible sans couleur |
|---|---|---|
| Minerais | Fragments irréguliers avec inclusions | Cristaux, veines, grain, profil cassé |
| Lingots | Bloc biseauté | Marque de coulée ou estampille |
| Plaques | Trois feuilles décalées | Épaisseur et découpe des angles |
| Tiges et poutres | Faisceau ou profilé | Section ronde, carrée ou en I |
| Fil | Bobine à flasques | Diamètre et type de noyau |
| Câble | Couronne avec attaches | Gaine, extrémités, connecteur |
| Engrenage | Roue dentée ajourée | Moyeu et taille des dents |
| Circuit | Carte peuplée | Pistes, composants et connecteur |
| Processeur | Boîtier avec contacts | Encoche, capot et broches |
| Moteur | Cylindre à ailettes | Arbre et flasque |
| Poudre | Sac ou bac ouvert | Niveau et granulométrie visibles |
| Fluide conditionné | Bidon identifiable | Bouchon et étiquette. Garder le symbole du fluide seul pour une conduite. |
| Composant quantique | Capsule lumineuse | Anneaux et cœur interne |

- [ ] Tester sur un même tapis des objets alternés, un bouchon, un tapis vide puis réutilisé et un changement de distance. Éviter qu’un ancien maillage reste associé au nouvel objet.
- [ ] Vérifier la concordance entre tapis, intérieur visible de machine, inventaire, glisser-déposer, recette, construction, recherche et encyclopédie.
- [ ] Mesurer la couverture par chapitre. Avant l’alpha, viser une icône pour chaque objet et bâtiment accessible au chapitre 1 et une forme identifiable pour chaque solide transportable de ce chapitre.

## 5. Inventaire, construction et encyclopédie

### Lire une case d’un coup d’œil

- [ ] Laisser l’image occuper la majorité de la case. Placer la quantité en bas à droite sur un fond contrasté. Garder la silhouette visible quand la pile est pleine.
- [ ] Afficher un contour au survol, un état de sélection distinct et l’image réelle sous le curseur. Signaler les destinations incompatibles pendant le déplacement.
- [ ] Conserver le déplacement d’une pile ou d’une demi-pile. Ajouter une quantité choisie, un tri stable, une recherche textuelle, des catégories, des filtres et des favoris.
- [ ] Présenter dans l’infobulle le nom, l’usage, la quantité, les recettes liées et le verrou technologique éventuel. Pour un bâtiment, ajouter coût, consommation, ports et fonction.
- [ ] Dans le menu de construction, montrer l’aperçu du bâtiment, les matériaux possédés et manquants, puis le moyen de débloquer le plan. Conserver les onglets par famille.
- [ ] Dans l’arbre, montrer les mêmes images sur les livraisons, plans et recettes. Un clic sur une pièce manquante doit permettre de retrouver sa provenance.
- [ ] Vérifier le tout en 1280 × 720, en 1440p et aux échelles d’interface extrêmes. Inclure noms longs, grandes quantités, infobulles près des bords et redimensionnement de fenêtre.

### Encyclopédie intégrée inspirée de JEI

Depuis un objet, naviguer dans les deux sens de la chaîne. Montrer les recettes alternatives, la machine, ses ports, les quantités par lot, les durées, les débits nominaux, l’énergie et les recherches requises. Distinguer une recette verrouillée d’un contenu encore absent du jeu.

| Action proposée | Contexte |
|---|---|
| R | Fabrication de l’objet survolé |
| U | Utilisations de l’objet survolé. Ailleurs, conserver l’arbre technologique. |
| A | Ajouter ou retirer un favori quand l’interface a le focus |
| Clic sur un ingrédient | Ouvrir sa fiche, avec retour à la fiche précédente et conservation du défilement |

Les touches sont provisoires. Prévoir des boutons visibles, des commandes réassignables et une priorité à la saisie de texte. Tester AZERTY et QWERTY. Construire les index ingrédients → recettes et produits → recettes à partir du catalogue résolu.

**Essai.** Depuis une recherche qui demande un moteur, retrouver le fil, la machine qui le fabrique et les matières premières, ajouter le fil aux favoris puis revenir à la recherche sans perdre sa position.

## 6. Machines, modules et animation

### Une boîte à outils industrielle commune

Créer des pièces de bibliothèque pour les châssis, pieds amortis, panneaux, boulons, grilles, ventilateurs, écrans, voyants, réservoirs, vérins, câbles, tuyaux et marquages de sécurité. Réserver les détails coûteux aux vues proches. La forme de l’outil doit suffire à reconnaître le procédé.

| Machine | Mouvement ou signal à viser |
|---|---|
| Extracteur | Tour laser, faisceau et halo liés à l’extraction. Conserver comme référence. |
| Four | Foyer, fumée et volant liés à la fusion. Conserver comme référence. |
| Broyeur | Trémie et cylindres dentés tournant en sens opposés |
| Laminoir | Rouleaux entraînant la matière entre deux montants |
| Presse | Descente du vérin, brève compression puis remontée |
| Assembleur | Bras manipulant les composants sur un établi |
| Tour | Rotation de la pièce et déplacement de l’outil |
| Fraiseuse | Tête d’usinage mobile sur trois axes |
| Bobineuse | Rotation de la bobine et déplacement latéral du guide |
| Fonderie | Bain incandescent et coulée périodique |
| Verrerie | Chambre chaude et sortie de pièces refroidies |
| Centrale à charbon | Turbine, vapeur et arrivée visible du combustible |
| Accumulateur | Cellules lumineuses liées à la charge réelle et signe du flux |
| Hangar | Pont roulant déplaçant des sous-ensembles |
| Station de prospection | Antenne en balayage, arrêt en cas de coupure, reprise à progression conservée |
| Hub, coffre et répartiteurs | Livraison, remplissage et voie de sortie visibles de l’extérieur |

- [ ] Compléter la liste depuis le catalogue, notamment pour la chimie, les pompes, les réservoirs, les puits et les ateliers spécialisés. Prioriser les machines rencontrées dans la première heure.
- [ ] Piloter la phase visible par le lot en cours. Tester alimentation partielle, pause, saturation, coupure et reprise hors champ. Une animation ne crée aucun objet.
- [ ] Garder à distance un indicateur simple quand l’animation fine est suspendue. Vérifier les ombres, les collisions, la visée des modules et le fantôme après remplacement du modèle.

### Identité à approfondir après la première passe

Les modules physiques doivent permettre de lire les choix d’ingénierie du joueur. Les exemples ci-dessous sont des propositions à prototyper sur un seul extracteur avant généralisation.

| Extension visible | Bénéfice | Coût ou contrainte |
|---|---|---|
| Tête laser haute puissance | Plus de débit | Appel électrique supérieur |
| Circuit de refroidissement liquide | Surcadence soutenue | Raccordement à un réseau de fluide |
| Séparateur minéral | Coproduit récupérable | Encombrement et sortie à gérer |
| Contrôleur intelligent | Consommation adaptée à la charge | Électronique avancée |
| Récupérateur thermique | Réemploi de chaleur | Débouché thermique à proximité |

Un bon module crée une décision de construction. Comparer les coûts, l’encombrement et les gains sur une même ligne, puis vérifier qu’une configuration ne domine pas systématiquement les autres.

## 7. Nature et lecture de l’île

### Premier plan

- [ ] Produire trois à cinq variantes par espèce pilote. Tester conifères élancés, feuillus à étages, bouleaux, arbres morts, saules près de l’eau et flore extraterrestre propre à certains biomes.
- [ ] Dériver taille, orientation, inclinaison et teinte d’une graine stable. Préserver les identifiants de récolte, les collisions et les gisements des anciennes sauvegardes.
- [ ] Animer légèrement les extrémités du feuillage. Garder les racines fixes et une direction de vent cohérente avec l’herbe.
- [ ] Composer des ensembles géologiques avec falaises stratifiées, blocs partiellement enterrés, éboulis et affleurements. Mousse sur les faces humides, tons ocres et érosion en zone sèche. Distinguer clairement rocher décoratif et gisement exploitable.
- [ ] Travailler les transitions entre sous-bois, clairière, rive et terrain industriel. Préserver la visibilité des ports, des chemins et des emplacements de construction.

### Horizon et niveaux de détail

Le [système actuel](worldgen.md) regroupe le décor par cases de 64 m. Par défaut, il disparaît vers 450 m et l’herbe s’arrête vers 70 m. Le terrain lointain reste visible. Ajouter d’abord une représentation des masses boisées, puis vérifier ce que l’on gagne à détailler chaque tranche.

| Distance expérimentale | Représentation proposée |
|---|---|
| 0–50 m | Modèles complets, petites plantes, vent et animations proches |
| 50–150 m | Branches simplifiées, petits détails fondus progressivement |
| 150–500 m | Géométries très légères regroupées par cellule |
| 500–1 500 m | Silhouettes texturées des arbres, avec plusieurs angles si nécessaire |
| 1,5–4 km | Groupes de canopées et masses de roche représentant une zone entière |
| Au-delà | Teinte du couvert au sol, relief et perspective atmosphérique |

Les seuils dépendent de la taille à l’écran, du champ de vision et du coût GPU. Prévoir un recouvrement progressif et des seuils d’entrée et de sortie différents. Éviter qu’un mouvement de caméra fasse alterner sans cesse deux modèles.

- [ ] Réutiliser la distribution réelle de la végétation pour les vues distantes. Lors d’une récolte, invalider seulement la zone concernée. Ne jamais faire réapparaître au loin une forêt rasée.
- [ ] Donner aux usines distantes une silhouette reconnaissable avec cheminées, hangars et grandes lignes. Conserver les repères importants sur les crêtes.
- [ ] Précharger les cellules dans le sens du mouvement, plafonner le travail par image et tester un demi-tour rapide, le vol et une téléportation.
- [ ] Comparer depuis une montagne, une plage et un bord de forêt à midi, au crépuscule et de nuit. Chercher les coupures circulaires, arbres flottants, changements de teinte et doubles silhouettes.

### Ambiance secondaire

Par ordre d’essai, vent et nuages mobiles, brume matinale dans les vallées, particules de pollen, lucioles, oiseaux et météo. Respecter les variations du soleil et l’éclairage nocturne des poteaux. Éviter de figer les ombres du soleil dans les textures. Mesurer chaque effet isolément.

## 8. Ergonomie et pilotage de l’usine

### Construction

**Avant l’alpha**, traiter les erreurs qui font perdre du temps ou des ressources.

- [ ] Prévisualiser les ports, le sens, la pente, les collisions et la cause d’un raccord impossible. Tester les traversées de machines, rochers et fondations.
- [ ] Prototyper les virages, les dénivelés et les ascenseurs verticaux. Préserver le débit, l’espacement et les objets en transit.
- [ ] Sécuriser le démontage d’un coffre plein. Prévenir toute perte si le remboursement ne tient pas dans l’inventaire. Prévoir une annulation de la dernière pose avec restitution cohérente.

**Ensuite**, réduire les gestes répétitifs.

- [ ] Étendre une grille de fondations en un geste, dupliquer une machine avec sa recette et remplacer un bâtiment en conservant les raccordements compatibles.
- [ ] Sélectionner une zone, afficher les coûts et remboursements avant démontage multiple, puis enregistrer des plans réutilisables.
- [ ] Pour les plans, prévisualiser orientation, terrain, collisions, stocks et recherches. Tester une pose interrompue sans duplication d’objets ni connexions orphelines.

### Terminal de supervision proposé

Débloquer progressivement la vue par machine, par réseau puis par usine. Afficher une fenêtre de mesure explicite et séparer production réelle, capacité théorique, consommation et variation de stock. Exemple fictif sur une minute, sans import ni export.

| Ressource | Production/min | Consommation/min | Solde/min |
|---|---:|---:|---:|
| Fer | 480 | 420 | +60 |
| Cuivre | 240 | 260 | −20 |
| Acier | 120 | 120 | 0 |
| Plastique | 180 | 145 | +35 |

- [ ] Historiser débits, taux d’utilisation, saturation des sorties, puissance produite et demandée, charge et autonomie des accumulateurs.
- [ ] Depuis un déficit, remonter aux consommateurs, ouvrir la carte sur la machine bloquée et consulter sa cause d’arrêt.
- [ ] Éviter de compter un objet à chaque transfert de tapis. Vérifier le bilan avec accumulation en coffre, import orbital et livraison au hub.

## 9. Performances et budgets

### Point de comparaison historique

Les chiffres proviennent des [mesures consignées](known-issues.md), sur Apple M4. Aucune nouvelle mesure n’a été effectuée pour cette feuille de route. Les résultats CPU du profil de développement et les essais graphiques en release décrivent des charges différentes.

| Mesure existante | Résultat approximatif |
|---|---:|
| Génération de l’île de 8 km | 1,4 s |
| Maillage initial des 256 tuiles | 120 ms |
| Pose de 1 000 bâtiments, réseau inclus | 165 ms |
| Tick de 1 000 bâtiments et 250 convoyeurs | 38 µs |
| Part d’un cœur à 20 Hz sur ce scénario | 0,076 % |
| Vue au sol près de la démo, synchronisation active | 60 FPS |
| Vue aérienne lointaine documentée | 30 FPS |

Le [test de charge](../src/simulation/sim_world.rs) répète 250 groupes générateur, poteau, extracteur et four. Il renseigne peu sur les gros réseaux de fluides, les plaques tournantes logistiques ou les ateliers complexes. Le pas de 50 ms à 20 Hz ne constitue pas un budget à consommer entièrement.

### Rendu en 2560 × 1440, synchronisation coupée

Référence historique sur 17 vues avec ombres hautes, MSAA ×4 et halo, autour de 18 à 20 ms par image. Les écarts suivants ont été mesurés dans des séries distinctes et ne s’additionnent pas directement.

| Réglage essayé | Gain indicatif par image |
|---|---:|
| Ombres coupées | 5 ms |
| Ombres basses | 2 ms |
| Filtrage matériel des ombres 2 × 2 | 1 ms |
| FXAA à la place du MSAA ×4 ou MSAA désactivé | 3 ms |
| Rendu 3D à 67 % / 50 % | 3 / 6 ms |
| Halo coupé | 0,5 ms |
| Brins d’herbe retirés | 0,3 ms |
| Retrait du petit décor, des arbres et des rochers dans l’essai documenté | Sous le bruit de mesure |

Conserver la végétation existante. Refaire les mesures après ajout des canopées distantes et des modèles détaillés. Sur le M4 sans ventilateur, le temps d’image documenté a déjà dérivé de 15,5 à 18 ms en cinq minutes.

### Ordre d’investigation GPU

1. Mesurer séparément la scène témoin proche et le panorama. Relever temps CPU/GPU, mémoire, appels de dessin et nombre d’instances lorsque les outils le permettent.
2. Comparer les niveaux de détail des bâtiments et les représentations groupées des forêts. Réduire les ombres des petits objets distants selon leur taille apparente.
3. Vérifier le regroupement déjà effectué par Bevy avant d’ajouter de l’instanciation spécifique pour tapis, arbres et rochers. Partager maillages et matériaux.
4. Tester atlas, fréquence réduite des animations distantes et suppression des détails invisibles. Garder les icônes précalculées et l’interface à pleine résolution.
5. Évaluer la résolution dynamique autour d’une cible de temps d’image. Limiter les oscillations lors des rotations de caméra.
6. Mesurer l’intérêt de l’occlusion dans une usine dense, puis du préchargement du terrain lors des déplacements rapides. Garder chaque optimisation seulement si son bénéfice est reproductible.

### Simulation et charge CPU

| Scénario proposé | Ce qu’il faut surveiller |
|---|---|
| 1 000 bâtiments | Reproduire la référence et ajouter une variante mixte |
| 10 000 bâtiments | Réseaux connectés, ateliers, répartiteurs intelligents, accumulateurs |
| 50 000 bâtiments | Viser moins de 5 ms par tick en régime stable, à vérifier |
| 100 000 bâtiments | Localiser le premier point de saturation et suivre la mémoire |
| 100 km de tapis | Comparer réseau vide, en débit nominal et entièrement bloqué |
| 1 000 réseaux de fluides | Mélanger pompes, réservoirs, ateliers et flux intermittents |
| Pose groupée de 500 bâtiments | Mesurer le pic de latence et le nombre de reconstructions |

Si le profilage les confirme, étudier ces pistes dans cet ordre.

- [ ] Dans [SimWorld](../src/simulation/sim_world.rs), réutiliser les vecteurs du bilan électrique et les tampons d’entrées, sorties et réservoirs. Examiner la copie des ports de chaque réseau de fluides.
- [ ] Dans [le réseau électrique](../src/simulation/energy.rs), conserver la grille spatiale existante. Évaluer une mise en cache des groupes d’accumulateurs tant que la topologie est stable.
- [ ] Regrouper les reconstructions de réseaux après une pose multiple. Comparer le résultat à une pose unitaire dans le même ordre.
- [ ] Étudier la mise en veille des machines bloquées avec réveil sur arrivée d’objet, libération de sortie, changement d’énergie, de recette ou de module.
- [ ] Reporter la parallélisation générale tant que le profilage ne la justifie pas. À nombre de ticks égal, les stocks, l’énergie, les livraisons et les états de recherche doivent rester identiques.

### Protocole reproductible

Depuis la racine du dépôt, garder un répertoire distinct pour chaque série. Les deux commandes de capture utilisent les options déjà documentées.

```sh
cargo test --features dev stress -- --ignored --nocapture
cargo run --release -- --seed 42 --demo --screenshot shots/genesis-avant/v.png --bench
cargo dev -- --seed 42 --demo --window 1280x720 --screenshot shots/genesis-ui/v.png --views machine,inventaire,construction
```

- [ ] Consigner révision, modifications locales, matériel, alimentation, résolution réelle, réglages, sauvegarde, heure en jeu et durée de chauffe. Garder la fenêtre visible et écarter les captures noires.
- [ ] Alterner référence et variante sur au moins trois passages. Répéter à chaud. Conserver la moyenne et la pire image par vue. Ajouter les percentiles 95 et 99 des temps d’image si les traces individuelles sont disponibles.
- [ ] Comparer la démo, la ligne de cuivre, une usine dense, une crête boisée et un déplacement rapide. Faire une série sans synchronisation verticale puis une vérification en conditions de jeu.
- [ ] Archiver les captures avant/après et les régressions. Aucun objectif ci-dessous ne vaut résultat acquis.

| Machine cible | Objectif proposé sur usine représentative | Budget par image |
|---|---|---:|
| HP OmniBook X, Core Ultra 7 258V | 1080p moyen, 60 FPS sous Windows et Linux | 16,67 ms |
| MacBook Air M4 | 1440p, 60 FPS soutenus à chaud | 16,67 ms |
| Ryzen 5 7600, RTX 5060 Ti 16 Go | 1440p, 120 FPS en qualité élevée | 8,33 ms |

## 10. Première alpha fermée

### Vérifications internes dès maintenant

- [ ] Tester automatiquement l’accessibilité des recherches. Pour chaque objectif, partir des ressources accessibles, des plans parents et des routes déjà ouvertes. Ajouter les sorties des recettes dont la machine, le coût de construction et les ingrédients sont accessibles. Répéter jusqu’à stabilisation.
- [ ] Intégrer les recettes alternatives, les fluides, les retours de mission, les déblocages facultatifs et les prérequis croisés. Signaler le premier élément bloquant et la chaîne qui y mène. Compléter cette analyse par une partie réelle pour les quantités et coûts de démarrage.
- [ ] Jouer en normal sans console, mode créatif ni accélération. Vérifier que les 50 plaques initiales permettent de démarrer et que les choix de dépense n’enferment pas le joueur.
- [ ] Chronométrer la première extraction, la carte, le premier relevé, le premier tapis, l’automatisation du cuivre, le charbon, les circuits et l’accès à Extraction orbitale. Distinguer recherche d’information, construction, transport et attente.
- [ ] Déplacer la station après un relevé, en réaliser un second, sauvegarder et retrouver les deux. Couper l’énergie au milieu d’un scan et vérifier la reprise.
- [ ] Recharger une usine en activité, retourner sur une ligne hors champ et tester une ancienne sauvegarde sur une copie. Suivre le [format de sauvegarde](save-format.md).
- [ ] Dresser la liste des blocages, pertes d’objets et incohérences d’affichage. Actualiser le README, les limites connues et la documentation de simulation. Créer un point de référence versionné après revue des fichiers.

### Conditions proposées pour inviter les premiers joueurs

| Domaine | Vérification |
|---|---|
| Identification | Le joueur retrouve sans aide une pièce sur un tapis, dans son inventaire et dans une recette. Les icônes du chapitre 1 sont couvertes. |
| Construction | Il pose et raccorde sa première ligne, comprend un refus de placement et corrige une erreur sans perdre son stock. |
| Diagnostic | Il distingue panne électrique, manque de matière et sortie pleine. |
| Monde | La vue depuis la crête conserve une forêt et des repères industriels. Aucun anneau de disparition évident sur le trajet retenu. |
| Continuité | La progression normale atteint le périmètre annoncé. La sauvegarde reprend sans perte ni duplication observée dans les scénarios testés. |
| Performance | Une configuration testée et ses réglages sont communiqués. Les ralentissements connus sont consignés. |

### Déroulement d’une session

Proposer de produire du fil de cuivre automatiquement, puis de préparer la prochaine recherche. Laisser le joueur découvrir l’interface. Consigner chaque demande d’aide, chaque détour et le moment où l’objectif devient clair. Arrêter le chronomètre si un bug technique empêche la suite.

| À relever | Question après la session |
|---|---|
| Premier blocage et solution tentée | Qu’est-ce que tu pensais devoir faire ici ? |
| Objets confondus ou recherches répétées | Quelle pièce n’as-tu pas reconnue ? |
| Temps passé à attendre | Qu’aurais-tu aimé pouvoir construire pendant ce temps ? |
| Choix libre après l’objectif | Qu’est-ce que tu voudrais essayer demain ? |

Le signal le plus intéressant après une session libre de deux à trois heures est l’envie spontanée de reprendre sa sauvegarde le lendemain. Distinguer les retours sur le plaisir de construire, la compréhension, la difficulté et les bugs.

## 11. Après Genesis, de l’île au Stargate

Les objectifs industriels reprennent le [plan des chapitres](TODO.md). La dernière colonne propose une nouvelle contrainte de jeu à explorer. Chaque destination doit modifier une décision prise sur l’île.

| Chapitre | Recherches / recettes / bâtiments prévus | Étape du catalogue | Problème de conception proposé |
|---|---|---|---|
| Île | 32 / 182 / 35 | Cartographie, production, calcul quantique et aérospatiale | Équilibrer débits, énergie et encombrement des modules |
| Aster | 5 / 56 / 2 | Rutile, titane orbital et rotations minières | Absorber les arrivages par lots et automatiser les départs |
| Nivéa | 4 / 26 / 2 | Pyrochlore, niobium, capteurs de flux et carottage | Introduire une contrainte thermique ou cryogénique |
| Iris | 4 / 44 / 2 | Cristaux prismatiques, optiques et métrologie spectrale | Maintenir une précision de fabrication |
| Umbra | 4 / 39 / 1 | Tuiles, lentilles, stabilisateurs et mise en énergie | Synchroniser les industries pour charger la porte |
| **Total** | **49 / 347 / 42** | **Ouverture du Stargate sur l’île** | **Faire converger les chaînes construites pendant la partie** |

### Aster, premier test d’équilibrage

Après l’aérospatiale, le plan prévoit 6 processeurs quantiques et 2 baies avioniques livrés au hub. Installer la plateforme et son raccord de service. Le premier vol est manuel. Le retour enregistré doit rendre disponible le raffinage extraplanétaire.

Avec la petite soute, le trajet de référence consomme 16 L de fluide propulsif. Compter 50 s aller, 48 s d’extraction, 50 s retour et 24 s de déchargement, soit **172 s pour 24 unités de rutile**. Cela représente environ 502 unités par heure si le quai est libre et le redémarrage immédiat.

| Transformation par lots | Résultat avec la première cargaison |
|---|---|
| 6 lots de 4 rutile → 4 sable | 24 sables |
| 6 lots de 4 sable → 3 oxyde | 18 oxydes |
| 6 lots de 3 oxyde → 4 charge chlorurée | 24 charges |
| 6 lots de 4 charge → 3 éponges | 18 éponges |
| 4 lots de 4 éponges → 4 alliages | 16 alliages et 2 éponges restantes |

Ce calcul suppose les autres réactifs disponibles, les recettes de base et aucun détournement de matière. Les 16 alliages couvrent exactement la livraison de recherche. Le berceau du kit de rotation exige encore des longerons en titane. Prévenir le joueur qu’un vol manuel supplémentaire est à prévoir s’il livre toute sa production.

- [ ] Tester un quai encombré, un réservoir insuffisant et une sauvegarde en vol. Vérifier que le carburant est débité une seule fois et la cargaison livrée une seule fois.
- [ ] Vérifier le premier retour dans [la recherche](../src/simulation/tech.rs), les objectifs affichés et la sauvegarde. Chronométrer ensuite le premier départ entièrement automatique.
- [ ] Distinguer le [décor animé de la vitrine](../src/stargate.rs) du futur chantier jouable. Construire, alimenter, sauvegarder et reprendre les neuf étapes de verrouillage selon le catalogue validé.

### Préparer les extensions

Conserver des identifiants stables, une validation stricte et des messages qui citent le fichier et l’entrée en erreur. À terme, tester un paquet local avec `manifest.json`, `recipes.json`, `buildings.json`, `technologies.json`, `models/` et `textures/`. Définir les dépendances, les conflits de noms et la conduite à tenir lorsqu’un paquet manque au chargement. L’interface publique attendra la stabilisation des formats.

## 12. Ordre de livraison proposé

| Étape | Livrable de sortie |
|---|---|
| 01 · Direction artistique | Scène témoin, vues de référence, conventions de matériaux et bibliothèque Blender |
| 02 · Objets | Familles 3D, tapis mixtes et inventaire des variantes manquantes |
| 03 · Icônes | Export automatique, planches contact et vérification des références |
| 04 · Interface | Inventaire, construction, recettes, glisser-déposer et arbre cohérents |
| 05 · Machines | Silhouettes propres aux ateliers du chapitre 1 et ports contrôlés |
| 06 · Animation | États mécaniques lisibles, reprise et fonctionnement hors champ vérifiés |
| 07 · Nature | Espèces et formations géologiques distinctes par biome |
| 08 · Horizon | Couvert forestier et repères industriels à longue distance |
| 09 · Encyclopédie | Fabrication, utilisations, favoris et navigation retour |
| 10 · Ambiance | Vent, brume et effets retenus après comparaison |
| 11 · Validation | Comparaisons avant/après, parcours normal et vérification des sauvegardes |
| 12 · Alpha | Sessions observées, bilan des blocages et priorités de correction |

Les mesures et essais accompagnent toutes les étapes. En cas de retard, réduire d’abord les variantes rares et les effets d’ambiance. Préserver la lisibilité des objets, des ports et des causes d’arrêt.

| Version indicative | Jalon |
|---|---|
| V0.2 Genesis | Refonte visuelle, ergonomie de base, équilibrage du chapitre 1 et alpha fermée |
| V0.3 | Premier lancement, Aster et rotations autonomes |
| V0.4 | Plans de construction, supervision et logistique avancée |
| V0.5 | Nivéa et nouvelles contraintes industrielles |
| V0.6 | Iris et précision |
| V0.7 | Umbra et chantier jouable du Stargate |
| V0.8 | Mégabases, performances et finition visuelle |
| V0.9 | Bêta publique, équilibrage et corrections |
| V1.0 | Sortie après validation du parcours complet |

**Premier travail à ouvrir dans le dépôt** — enregistrer la ligne de cuivre témoin, produire les trois formes et leurs icônes, puis les regarder en jeu à taille réelle avant de lancer les exports en série.
