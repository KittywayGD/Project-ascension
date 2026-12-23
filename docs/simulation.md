# Simulation

> État : **V0.1** — horloge à pas fixe, sept ressources, extracteurs, four, machines à recettes (laminoir, assembleur, broyeur), coffre, hub, modules, réseau électrique, convoyeurs, simulation hors champ, arbre techno à branches et coûts de construction.

## Démarrer une usine (mode normal)

Une nouvelle partie démarre avec **50 plaques de fer** : de quoi poser extracteur, four, brûleur à biomasse, poteau et hub.

1. **Récolte** des arbres et des buissons (clic gauche hors construction) : +10 biomasse par arbre, +4 par buisson. Pose un **brûleur à biomasse**, dépose-y la biomasse (E), puis un **poteau** à moins de 10 m : un câble apparaît.
2. Pose un **extracteur** sur un gisement de fer, relié au réseau (ajoute des poteaux pour faire la distance).
3. Pose un **four** relié au réseau. Prends le minerai de l'extracteur (E, « Tout prendre ») et dépose-le dans le four : il en fait des plaques.
4. Pose un **hub** et livre-lui des plaques à la main (« Livrer tout l'inventaire ») : à 50 plaques de fer, les **convoyeurs** se débloquent.
5. Automatise : convoyeurs de la sortie de l'extracteur (bloc jaune) à l'entrée du four (bloc bleu), puis du four au hub.
6. Livre 40 plaques de cuivre : le **laminoir** se débloque (fils de cuivre, tiges de fer). Avec ses fils et ses tiges, livre de quoi finir **Assemblage industriel** : l'**assembleur** se débloque, et il se construit avec ce que le laminoir fabrique.
7. Engrenages et tiges ouvrent les **moteurs électriques**, et les moteurs le **broyeur** : le minerai broyé donne deux fois plus de plaques.
8. Appuie sur **U** pour consulter les branches. La pierre et le charbon ouvrent la sidérurgie ; l'or ouvre l'électronique avancée ; pétrole et uranium mènent aux chaînes de polymères, de fusion et de calcul quantique.

Les bâtiments se choisissent dans le **menu de construction** (B), qui affiche leur prix et les outils encore verrouillés.

## Arbre technologique et coûts (`src/simulation/tech.rs`)

- Les **20 recherches** forment un graphe à prérequis. Les livraisons **cumulées** de tous les hubs comptent depuis le début de la partie ; la progression se déduit des livraisons sauvegardées. Une recherche se termine dès que ses prérequis et ses quantités sont remplis.
- **U** ouvre le graphe en jeu. Chaque carte affiche l'état, les quantités livrées, les recherches parentes et le déblocage.

| Recherche | Prérequis | Livrer au hub (cumulé) | Débloque |
|---|---|---|---|
| Fondations industrielles | — | — | extracteur, brûleur à biomasse, poteau, four, coffre, hub |
| Centrale à charbon | Logistique + Laminage | 50 charbons + 50 fils de cuivre | centrale à charbon |
| Logistique mécanisée | Fondations | 50 plaques de fer | convoyeurs, répartiteur, fusionneur |
| Laminage et tréfilage | Fondations | 40 plaques de cuivre | laminoir, fils de cuivre, tiges de fer |
| Taille de la pierre | Fondations | 100 pierres + 80 plaques de fer | fondations, briques de pierre |
| Assemblage industriel | Logistique + Laminage | 100 plaques de fer + 50 tiges de fer + 100 fils de cuivre | assembleur, engrenages |
| Composants mécaniques | Assemblage | 40 engrenages + 40 tiges de fer | moteurs électriques, module de vitesse |
| Broyage du minerai | Mécanique | 10 moteurs électriques + 40 engrenages | broyeur, minerais broyés |
| Électronique de base | Assemblage | 50 fils de cuivre + 100 plaques de fer | circuits |
| Chimie du carbone | Assemblage + Pierre | 60 charbons + 30 briques | carbone |
| Sidérurgie | Mécanique + Carbone | 80 carbones + 300 plaques de fer | plaques d'acier |
| Métallurgie de l'or | Assemblage + Cuivre | 50 plaques d'or + 100 plaques de cuivre | circuits avancés |
| Électronique avancée | Or + Électronique | 50 circuits avancés + 100 circuits | module d'efficacité |
| Prospection pétrolière | Acier + Électronique avancée | 80 pétroles bruts + 50 plaques d'acier | plastique |
| Polymères industriels | Pétrole + Carbone | 50 plastiques + 100 carbones | batteries |
| Stockage électrochimique | Polymères + Électronique avancée | 40 batteries + 30 circuits avancés | cellules énergétiques |
| Enrichissement de l'uranium | Acier + Électronique avancée | 80 plaques d'uranium + 50 circuits avancés | barres de combustible |
| Ingénierie nucléaire | Enrichissement | 25 barres uranium + 200 plaques d'acier | cœurs nucléaires |
| Ingénierie de fusion | Nucléaire + Stockage | 10 cœurs nucléaires + 30 cellules | cœurs de fusion |
| Calcul quantique | Fusion + Électronique avancée | 10 cœurs de fusion + 100 circuits avancés | processeurs quantiques |

- **Prix** (pris dans l'inventaire du joueur). Le kit de départ se paie en plaques de fer : extracteur 10, brûleur à biomasse 8, four 8, coffre 4, poteau 2, hub 15. Ensuite, **chaque machine se construit avec ce que la précédente fabrique** (un test le vérifie) : laminoir 12 plaques de fer + 6 de cuivre ; assembleur 10 plaques de fer + 10 tiges + 10 fils ; broyeur 10 plaques de fer + 10 engrenages + 4 moteurs ; centrale à charbon 20 plaques de fer + 10 tiges + 20 fils ; fondation 6 pierres ; répartiteur et fusionneur 6 plaques de fer chacun. Convoyeur 1 fer par tranche de 2 m ; module de vitesse 2 moteurs + 5 circuits ; module d'efficacité 5 plaques de fer + 10 circuits.
- Le paiement est **tout ou rien** : s'il manque une plaque, la pose est refusée (fantôme rouge, motif dans le bandeau).
- **Démonter rembourse** le prix et rend le contenu de la machine, y compris les convoyeurs et modules qui partent avec un bâtiment. Ce qui ne tient pas dans l'inventaire est perdu, et le bandeau le dit.
- Le **générateur créatif** (100 kW sans combustible) n'existe qu'en mode créatif. Ceux d'une ancienne partie normale continuent de tourner, mais on n'en construit plus.
- **Mode créatif** (choisi à la création du monde, toujours actif avec `--demo`) : tout est débloqué et gratuit ; le démontage rend seulement le contenu.

## Hub de livraison (`src/simulation/hub.rs`)

- Le **hub** accepte tout objet, par convoyeur (entrée à l'arrière) ou à la main (« Livrer tout l'inventaire » dans son panneau). L'objet est **consommé** : il quitte le jeu et est compté.
- Les livraisons de tous les hubs s'additionnent et font avancer les recherches. La prochaine recherche accessible est affichée en haut à droite, avec une notification au déblocage.
- Le hub n'a pas besoin d'énergie. Son voyant est vert quand un convoyeur lui apporte quelque chose.

## Simulation hors champ (M6)

- `SimWorld` contient **tout** l'état de jeu ; l'affichage en est une projection.
- L'affichage d'un bâtiment est **chargé** quand le joueur passe à moins de 150 m, et **déchargé** au-delà de 170 m (l'écart évite les clignotements à la limite). Ses modules, ses convoyeurs et ses câbles suivent.
- La simulation ne sait pas où est le joueur : une usine déchargée produit exactement comme si on la regardait. Au retour, l'affichage est recréé depuis l'état de simulation : rien n'est dupliqué ni remis à zéro.
- Le terrain (512 m) reste entièrement affiché : rien ne justifie encore de le découper par distance.
- Jeu fermé : aucune production hors ligne. Il n'y a pas encore de sauvegarde (V0.1).

## Modules (`src/simulation/modules.rs`)

- **Noyau** : l'extracteur, le four et les machines à recettes (laminoir, assembleur, broyeur) ont chacun **2 emplacements** sur le toit. Le générateur, le poteau et le coffre n'en ont pas.
- **Pose** : choisis un module dans le menu de construction, puis vise une machine. Le fantôme se place sur l'emplacement libre le plus proche du point visé ; clic gauche pour le fixer.
- **Retrait** : clic droit sur le module en mode construction, ou bouton « Retirer » dans le panneau de la machine (E). Le contenu de la machine n'est pas touché. Démonter la machine retire ses modules.
- **Effets** (bonus **additifs**) :

  | Module | Vitesse | Consommation |
  |---|---|---|
  | Vitesse | +50 % | +60 % |
  | Efficacité | — | −30 % |

  Exemples : 2 modules de vitesse donnent ×2 en vitesse et 220 % de consommation ; vitesse + efficacité donnent ×1,5 en vitesse et 130 % de consommation. La vitesse ne descend jamais sous 100 %, ni la consommation sous 20 %.
- **Calcul** : la vitesse `v` (%) multiplie l'avancement à chaque tick (`r × p × v` pour l'extracteur, `p × v` pour le four), toujours en entiers. La puissance demandée vaut `nominale × consommation / 100`. Les stats sont recalculées immédiatement à chaque pose ou retrait.
- Un extracteur normal avec un module de vitesse produit 45/min pour 48 kW. Un four à ×2 sort une plaque par seconde.
- La pastille d'un module s'allume quand sa machine travaille.

## Convoyeurs (`src/simulation/logistics.rs`)

- **Point à point** : on clique la sortie d'un bâtiment (bloc jaune), puis l'entrée d'un autre (bloc bleu). Le tapis est droit, mesure de 0,5 à 40 m, et ne doit pas passer sous le terrain.
- **Répartiteur** (1 entrée derrière, 3 sorties devant, à gauche, à droite) et **fusionneur** (3 entrées derrière, à gauche, à droite, 1 sortie devant) : une file de 2 objets, servie **à tour de rôle**. Le répartiteur passe à la sortie suivante après chaque objet et saute une sortie bloquée ; le fusionneur prend ses entrées tour à tour et saute une entrée vide. Le tapis se branche sur la sortie libre la plus proche de son arrivée. Pas d'énergie, pas de filtre (pour l'instant).
- **Ports** : l'extracteur n'a qu'une sortie (à l'avant). Le four a son entrée à l'arrière et sa sortie à l'avant (gueule sur le côté gauche). Le coffre a son entrée à l'arrière et sa sortie à l'avant. Le laminoir et le broyeur ont une entrée à l'arrière et une sortie à l'avant. L'assembleur a **trois entrées** côte à côte à l'arrière et sa sortie à l'avant ; le tapis se branche sur l'entrée libre la plus proche du point visé. Un seul convoyeur par port.
- **Vitesse** : 1,5 m/s, avec au moins 1 s d'écart entre deux objets, soit **60 objets/min au maximum**. Un tapis de `L` m contient au plus `⌊L / 1,5⌋ + 1` objets.
- **Calcul** : chaque objet a un âge entier en ticks ; il arrive quand son âge atteint la durée du trajet. À chaque tick, dans l'ordre des identifiants : les objets avancent, celui du bout est livré si l'entrée l'accepte, puis un objet est pris à la source s'il y a la place.
- **Conservation** : un objet quitte la source au moment exact où il monte sur le tapis, et n'en descend qu'au moment exact où la destination l'accepte. Si l'entrée est pleine ou refuse l'objet (par exemple une plaque dans un four), le tapis s'accumule en gardant l'écart, puis cesse de prendre. Rien n'est perdu.
- Les convoyeurs ne consomment pas d'énergie en V0. Démonter un convoyeur, ou l'un de ses bâtiments, détruit les objets en route (mode créatif).
- **Affichage** : chaque tapis a un petit stock de cubes colorés, recyclés pour montrer les objets en route. Ce ne sont pas des entités physiques par objet.

## Coffre et glisser-déposer

- Le **coffre** a 18 cases avec des piles de 100, et accepte tout objet. Il donne ses objets en commençant par sa dernière case non vide.
- Dans les menus, on **glisse une case sur une autre** : vers une case vide, la pile s'y déplace ; vers une pile du même type, elle la complète ; vers une pile d'un autre type, les deux s'échangent. Ça marche entre inventaire et coffre, et de l'inventaire vers l'entrée du four. L'entrée et les sorties des machines se vident vers une case de l'inventaire. Chaque déplacement conserve exactement les objets.

## Principes

- La simulation est un état en **Rust pur** (`SimWorld`, `src/simulation/sim_world.rs`), indépendant de Bevy et du rendu. Les entités 3D ne font qu'afficher cet état : une machine produit même quand elle n'est pas à l'écran.
- Elle avance par **ticks fixes** de 20 Hz (`TICK_RATE_HZ`, valeur provisoire), dans `FixedUpdate`, indépendamment des FPS. En pause, elle s'arrête.
- **Tout est entier** : temps en ticks, débits en unités/minute, accumulateurs entiers. Pas de flottant, donc pas de dérive ni de perte.
- Les machines sont parcourues dans l'ordre de leur `BuildingId` (`BTreeMap`) : le résultat ne dépend pas de l'ordre d'itération de l'ECS.
- Le résultat ne dépend que du **nombre de ticks**, pas de leur regroupement par frame (test `result_depends_only_on_the_number_of_ticks`).

## Gisements : réserve infinie, débit limité

- Un gisement (`src/world/deposits.rs`) n'a **pas de stock** et ne s'épuise jamais. Seul le débit de l'extracteur limite la production.
- Pour les ressources, le fer est **obligatoire** : le contrôle `check_quotas` le vérifie après génération. Le cuivre est présent mais facultatif pour l'instant.
- Chaque carte garantit un **gisement de fer de départ** à 64 m au plus du point d'apparition, accessible à pied sans traverser d'eau profonde. S'il n'y en a pas, il est créé de façon déterministe (recherche en spirale autour du spawn).

## Extracteur

| Pureté | Multiplicateur | Débit |
|---|---|---|
| Impur | 50 % | 15 /min |
| Normal | 100 % | 30 /min |
| Pur | 200 % | 60 /min |

- **Débit** = `EXTRACTOR_BASE_RATE_PER_MIN` (30) × pureté.
- **Calcul** : à chaque tick, le débit `r` s'ajoute à un accumulateur. Chaque fois qu'il atteint `TICKS_PER_MINUTE` (1 200), une unité est produite. Après `n` ticks, la production vaut exactement `⌊n × r / 1200⌋`.
- **Sortie** : un inventaire borné de 50 unités. Quand il est plein, l'extracteur passe à l'état `bloqué (sortie pleine)` : la production est suspendue, la progression conservée, et elle reprend dès qu'il y a de la place.
- **Débit mesuré** : le nombre d'unités produites pendant la dernière minute simulée (extrapolé si l'extracteur a moins d'une minute).
- **Conditions de fonctionnement** : être allumé, avoir de la place en sortie, et recevoir du courant. Sans courant : `sans énergie`. À alimentation partielle `p`, la machine tourne à `p` × sa vitesse.

## Four

- **Recettes** : minerais de fer et de cuivre → plaques en **2 s** ; minerai d'or → plaque d'or en **3 s** ; minerai d'uranium → plaque d'uranium en **4 s** ; minerai de fer ou de cuivre **broyé** → plaque en **1 s**, à pleine puissance.
- Le **minerai déposé** choisit la recette. L'entrée et la sortie (50 chacune) ne contiennent qu'un type à la fois : on ne mélange pas, et le cuivre n'est accepté qu'une fois la sortie de plaques de fer vidée.
- Le minerai n'est **consommé qu'à la fin** d'une fabrication, et une seule fois. Une coupure de courant ou une sortie pleine suspend la fabrication sans la perdre.
- États : `actif`, `en attente d'entrée`, `bloqué (sortie pleine)`, `sans énergie`, `éteint`. Le four ne demande du courant que s'il peut fabriquer.

## Machines à recettes (`Crafter` et `CraftRecipe` dans `src/simulation/production.rs`)

Le **laminoir**, l'**assembleur** et le **broyeur** sont la même machine (`Crafter`) avec une liste de recettes différente. Toutes les recettes sont dans **une seule table** (`CraftRecipe::def`) : machine, ingrédients (3 au plus), produit, durée. Chaque recette a **un seul produit** : pas de sous-produit à trier.

- La **recette se choisit** dans le panneau (E), parmi celles de la machine. Changer de recette rend d'abord au joueur le contenu de la machine ; si l'inventaire est trop plein pour tout reprendre, la recette ne change pas.
- **Recettes** (à pleine puissance, sans module), calées sur un extracteur normal (30/min) : un broyeur suit un extracteur (60 minerais broyés/min), un four suit un broyeur (60 plaques/min), un laminoir suit un four (30 plaques → 60 fils ou tiges/min).

| Machine | Recette | Ingrédients | Produit | Durée |
|---|---|---|---|---|
| Broyeur (60 kW) | Fer broyé | 1 minerai de fer | 2 minerais de fer broyés | 2 s |
| Broyeur | Cuivre broyé | 1 minerai de cuivre | 2 minerais de cuivre broyés | 2 s |
| Laminoir (30 kW) | Fil de cuivre | 1 plaque de cuivre | 2 fils | 2 s |
| Laminoir | Tige de fer | 1 plaque de fer | 2 tiges | 2 s |
| Assembleur (40 kW) | Engrenage | 2 plaques de fer | 1 engrenage | 4 s |
| Assembleur | Moteur électrique | 1 engrenage + 2 tiges + 4 fils | 1 moteur | 6 s |
| Assembleur | Circuit | 1 plaque de fer + 3 fils | 1 circuit | 3 s |
| Assembleur | Brique de pierre | 2 pierres | 1 brique | 2 s |
| Assembleur | Carbone | 2 charbons | 1 carbone | 2 s |
| Assembleur | Plaque d'acier | 2 plaques de fer + 1 carbone | 1 plaque d'acier | 5 s |
| Assembleur | Plastique | 2 pétroles bruts + 1 carbone | 2 plastiques | 5 s |
| Assembleur | Circuit avancé | 2 circuits + 1 plaque d'or | 1 circuit avancé | 8 s |
| Assembleur | Batterie | 2 plaques de cuivre + 1 plastique | 1 batterie | 8 s |
| Assembleur | Barre de combustible | 2 plaques d'uranium + 1 plaque d'acier | 1 barre | 12 s |
| Assembleur | Cœur nucléaire | 2 barres + 1 circuit avancé | 1 cœur | 20 s |
| Assembleur | Cellule énergétique | 2 batteries + 1 circuit avancé | 1 cellule | 18 s |
| Assembleur | Cœur de fusion | 1 cœur nucléaire + 2 cellules énergétiques | 1 cœur | 30 s |
| Assembleur | Processeur quantique | 1 cœur de fusion + 2 circuits avancés | 1 processeur | 45 s |

Les recettes verrouillées restent visibles dans le panneau, avec la recherche qui les débloque.
- **Sauvegardes** : les anciens assembleurs (deux entrées, variante `Assembler`) se chargent comme des machines à recettes à trois entrées. Un assembleur réglé sur le fil de cuivre, qui se fait maintenant au laminoir, perd sa recette au chargement ; son contenu reste à reprendre.
- Chaque ingrédient a **son entrée** (50 places) ; un objet qui arrive, par tapis ou à la main, va dans l'entrée de son type, quel que soit le port. Un objet que la recette n'utilise pas est refusé : le tapis s'accumule.
- **Gabarit** (creuset en céramique, photomasque) : certaines recettes demandent un outil posé dans le logement de gabarit de la machine (un seul objet, par tapis ou à la main). Sans lui, la machine attend ; il n'est **jamais consommé**. Il est rendu avec le reste au changement de recette et à la démolition.
- Les ingrédients ne sont **consommés qu'à la fin** d'une fabrication, tous ensemble. Il faut aussi la place pour le produit entier en sortie (50) : 49 fils ne laissent pas la place pour 2 de plus.
- La puissance (laminoir 30 kW, assembleur 40 kW, broyeur 60 kW) n'est demandée que si la machine peut fabriquer. États : `actif`, `aucune recette choisie`, `en attente d'entrée`, `bloqué (sortie pleine)`, `sans énergie`, `éteint`.

## Fluides (`src/simulation/fluids.rs`)

Les fluides (`FluidKind` : les objets « transport par conduite » du catalogue, eau douce et air comprimé en tête) ne sont **jamais des objets** : pas d'inventaire, pas de tapis, pas de hub. Ils vivent dans des **cuves** (100 unités par prise de machine) et circulent par **conduites**.

- **Pompes** : la pompe à eau douce se pose **dos à l'eau** (même règle que le générateur à charbon) ; la prise d'air se pose n'importe où. Débit lu dans le catalogue (`litres_per_min`, `normal_cubic_metres_per_min`), électricité demandée seulement si la cuve a de la place.
- **Conduites** : posées comme les tapis, droites, d'une prise à une autre, 0,5 à 40 m, 1 section de tuyau par 4 m (catalogue `FluidPipe`). Une prise accepte 4 conduites. Une conduite ne contient rien : seul l'**ensemble connecté** compte.
- **Réseau** : tout ce qui est relié forme un réseau (union-find recalculé à chaque pose/retrait, jamais sauvegardé). **Un seul fluide par réseau** : relier deux réseaux de fluides différents est refusé. Pas de pression, partage instantané.
- **Prises** : sortie (pompe, machine dont la recette produit un fluide), entrée (une par fluide consommé par les recettes de la machine), tampon (réservoir : deux prises, une seule cuve, capacité du catalogue).
- **Chaque tick**, par réseau, dans l'ordre des identifiants : sorties → entrées, surplus → réservoirs, réservoirs → entrées. Rien ne se perd : un réseau plein bloque ses producteurs (`bloqué (sortie pleine)`).
- **Perte assumée** (le message le dit) : vider une cuve, changer de recette, démolir une machine qui contient du fluide. Retirer une conduite ne perd rien.
- **Recettes** : une recette a au plus 3 ingrédients solides et 2 fluides ; son produit est un objet **ou** un fluide (`Product`). Machines à fluides : réacteur de procédé, colonne de fractionnement (produit un fluide, pas de sortie tapis), cuve d'électrolyse ; le tour et la bobineuse ont aussi une prise pour leurs recettes à fluide (émulsion, pâte de rodage, vernis d'imprégnation).

## Réseau électrique (`src/simulation/energy.rs`)

- **Unités** : puissance en **watts** (entiers, suffixe `_w`), énergie en joules (`_j`), durées en ticks.
- **Production** : les générateurs à combustible (`src/simulation/generators.rs`) **offrent** leur puissance tant qu'il leur reste du combustible, et n'en brûlent que **ce que le réseau consomme** : chaque tick, `puissance × charge`, où la charge est la part demandée de la puissance offerte du réseau (`PowerGrid::load_of`). Sans machine qui travaille, rien ne brûle. L'unité entamée garde son reste en joules, sauvegarde comprise.

| Générateur | Puissance | Combustible | Énergie par unité | À pleine charge | Pose |
|---|---|---|---|---|---|
| Brûleur à biomasse | 80 kW | biomasse (récoltée sur la végétation) | 1,6 MJ | 1 unité / 20 s | n'importe où ; entrée à l'arrière |
| Centrale à charbon | 200 kW | charbon | 4 MJ | 1 unité / 20 s | au bord de l'eau, dos à la mer ; charbon par l'avant |
| Générateur créatif | 100 kW | aucun | — | — | mode créatif seulement |

  Réserve de 50 unités, remplie par tapis, à la main (« Déposer du combustible ») ou par glisser-déposer. Un brûleur fait tourner un extracteur et un four ; une centrale, une petite chaîne de laminoir, assembleur et broyeur.
- **Demande** : un extracteur en marche demande 30 kW, un four 50 kW, un laminoir 30 kW, un assembleur 40 kW, un broyeur 60 kW. Une machine éteinte, pleine ou sans minerai ne demande rien.
- **Connexions** : un poteau relie tout bâtiment dont le centre est à **10 m** ou moins (machines et autres poteaux). Deux machines ne se relient jamais directement. Les câbles sont visibles.
- **Réseaux** : composantes connexes du graphe (union-find), recalculées **uniquement à la pose ou au retrait** d'un bâtiment.
- **Surcharge : satisfaction proportionnelle.** Chaque tick, `p = min(1000, 1000 × produit / demandé)` millièmes, arrondi à l'inférieur. Toutes les machines du réseau tournent à `p`. Exemple : 100 kW pour 110 kW demandés donne `p` = 909, et un extracteur à 30/min produit environ 27/min.
- Les tests couvrent un réseau isolé, un câble coupé, la reconnexion, la surcharge, les boucles et un générateur éteint.

## Objets et inventaire (`src/inventory.rs`)

- Les **ressources** (`ResourceKind`) sont le fer, le cuivre, l'or, la pierre, le charbon, le pétrole et l'uranium ; les **objets** (`ItemKind`, tous les solides du catalogue) sont ce qu'on transporte. Les extracteurs produisent les matières brutes, le broyeur double le minerai, le four fond les minerais métalliques, le laminoir et l'assembleur fabriquent les composants.
- L'inventaire du joueur a 27 cases, avec des piles de 100. Un ajout complète d'abord les piles existantes, puis remplit les cases vides dans l'ordre.
- **Conservation** : `transfer` retire de la machine exactement ce qu'il ajoute à l'inventaire, jamais plus que la place libre. Le reste attend dans la machine.
- **Menu ouvert** (Tab, ou E sur un extracteur) : la souris est libre et le joueur immobile, mais la simulation **continue**. Seule la pause (Échap) la fige.

## Placement (règles dans `src/building/placement.rs`)

- Un extracteur ne se pose **que sur un gisement libre** et **s'aligne sur son centre**. Hors gisement, le fantôme se cale sur une grille de 1 m.
- **Fondation automatique** : un socle va de 30 cm sous le point le plus bas de l'emprise (3 × 3 m) jusqu'à 5 cm au-dessus du point le plus haut. La machine repose sur ce plateau.
- La pose est refusée dans l'eau, hors gisement, sur un gisement déjà équipé, sur un rocher, sur de la végétation (à récolter d'abord) ou sur le joueur.
- **Fondations** (dalles de 4 × 4 m) : alignées sur une **grille mondiale de 4 m**. Posée sur le terrain, une dalle a son dessus juste au-dessus du point le plus haut de son emprise, arrondi au **demi-mètre** (des dalles voisines tombent au même niveau), avec un pilier jusqu'au sol (8 m au plus) ; elle peut avoir les pieds dans 3 m d'eau. Viser le **côté** d'une dalle pose la suivante dans la case voisine, **au même niveau** (refusé si le relief dépasse) ; viser le **dessus** l'empile, **1 m** plus haut. Un bâtiment visé sur le dessus d'une dalle s'y pose **à plat, sans socle**, à condition d'être entièrement porté par des dalles au même niveau (sinon : « le bâtiment déborde »). Une dalle qui porte quelque chose ne se démonte pas. On monte d'une dalle à sa voisine sans sauter (marche de 55 cm), et on saute (1 m) pour monter dessus depuis le sol.
- **Centrale à charbon** : sa **prise d'eau** (3 m derrière son centre) doit plonger dans au moins 50 cm d'eau. Elle peut avoir les pieds dans l'eau (3 m de fond au plus sous son centre) : son plateau reste 40 cm au-dessus de la mer, sur des pilotis de 6 m au plus. Des gisements de charbon côtiers sont générés près des rivages pour l'alimenter. Le motif s'affiche dans le bandeau du mode construction.
- **Rotation** par quarts de tour (R). La sortie, le bloc jaune, regarde vers le nord (-Z) à 0. Elle servira à la logistique en M5.
- En V0 (mode créatif), la pose est gratuite et le démontage détruit le contenu de la sortie.

## Outils de test

| Touche | Effet |
|---|---|
| T ou / | Console (builds debug). `/speed 1`, `/speed 10` ou `/speed 100` règle la vitesse (chaque tick fixe exécute N ticks de simulation). `/help` liste les autres commandes |
| I | +10 dans la machine visée : sortie de l'extracteur, minerai de fer en entrée du four, ou chaque ingrédient de la recette d'une machine à recettes |
| O | Vide la sortie de la machine visée (pour tester la reprise) |

L'overlay F3 affiche, pour la machine visée, son état, son débit réel et théorique et le contenu de sa sortie. Il affiche aussi le résumé de toutes les machines.
