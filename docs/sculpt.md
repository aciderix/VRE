# VRE 0.8 · Sculpture guidée et ajustement des contacts

## Produire une variante

L’opération Rust `vre::components::volume::sculpt` prend les mêmes dossiers d'entrée que [volume](volume.md), une étude typée Study et un répertoire de sortie neuf. Elle recalcule la grille volumétrique et garde les mesures du résultat initial avant la sculpture. Les données intermédiaires de la version 0.6 ne sont donc pas nécessaires au calcul. L’exemple ci-dessous suppose que les deux archives des projets parents ont été extraites dans Phase1-HQ et Phase3.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
vre sculpt ../Phase1-HQ/projets/pendentif ../Phase3/projets/pendentif studies/pendentif.json essai
vre inspect essai
vre point essai 0 950 300
```

Dans l'étude livrée, le point de l'exemple est associé au guide volute-0-0. La variation de profondeur visible vers la caméra est d'environ 1,15 pixel de référence. L'entrée art.guide indique le guide dominant dans le profil demandé. Une zone protégée peut avoir un guide et un déplacement nul. Le champ art.scene_lift_px concerne la première surface de toute la scène. Les intervalles 3D de point restent ceux de body seul.

## Paramètres de sculpt.v1

La CLI accepte `vre sculpt PROJECT ASSEMBLY STUDY NEW_DIR`. Le JSON de l'étude est limité à 256 Kio. Les champs sont obligatoires sauf indication contraire. Les unités restent relatives à la hauteur de la vue. Une hauteur d'un pixel en profondeur correspond à 1 divisé par la hauteur du cadre en pixels.

| Champ | Contrat |
|---|---|
| asset, source_sha256 | Identité du sujet et empreinte de la vidéo de l'assemblage |
| volume | Paramètres [volume.v1](volume.md) avec part égal à body |
| passes | De 0 à 8 itérations de lissage. Zéro désactive le lissage |
| fit_px | Correction maximale de profondeur du dos des inserts de 0 à 4 pixels. Zéro désactive le réglage |
| seat_px | [Réduction des chevauchements](seats.md) après sculpture. Facultatif, désactivé si absent. Valeur strictement positive, au plus 2 pixels et au plus fit_px |
| rim_px | Correction maximale du contour frontal d'un insert de 0 à 0,36 pixel. Facultatif, zéro par défaut |
| strokes | De 0 à 96 gestes. Un tableau vide permet d'étudier le lissage et les contacts seuls |
| id | Identifiant unique stable du geste, de 1 à 64 caractères alphanumériques ASCII, tiret ou souligné |
| points | De 2 à 128 couples [x,y] dans la vue décodée, origine au centre du pixel supérieur gauche. Longueur polygonale de 3 à 5 500 pixels |
| radius_px | Rayon du profil de 1,2 à 16 pixels |
| lift_px | Hauteur de 0,1 à 4 pixels, inférieure ou égale au rayon. Depuis 0.10, [gravure](interpret.md) de −0,6 à −0,1 pixel |
| dark | Depuis 0.10, contraste sombre si true. Facultatif, false par défaut |
| search_px | Recherche de part et d'autre du tracé de 0 à 5 pixels. Zéro maintient la ligne initiale |

Modifier une copie de l'étude pour faire varier un geste en conservant son identifiant. Le calcul recrée une branche complète. Le répertoire est publié par renommage après validation. Ctrl+C annule aux points de contrôle. Les dossiers d'entrée sont en lecture seule. Pour annuler, reprendre l'étude ou la branche précédente. Les sorties de deux variantes peuvent être comparées via relief.png, leurs cartes delta.png et les contrôles de silhouette.

Le nombre de visites de pixels pour la génération des profils est limité à 90 millions. La subdivision autorise au plus 480 000 milieux d'arêtes par passe. Les erreurs d'identité, les gestes hors limites, les dépassements de budget et les problèmes de topologie entraînent une erreur JSON. Les requêtes inspect et point vérifient les empreintes des fichiers. Les anciennes branches de volume.v1 restent lisibles.

## Interpréter la géométrie

Les guides de départ sont des choix artistiques. Le moteur échantillonne des courbes de Catmull-Rom et recherche le contraste entre le centre et les deux flancs. Les corrections transversales sont régularisées. Le profil de hauteur est proportionnel au carré de 1 moins la distance normalisée au carré. Le recouvrement de deux traits retient la hauteur la plus élevée. Les parties de support touchées par les rayons à intervalles multiples sont verrouillées. Les régions proches des arêtes ou à fort contraste sont exclues du lissage. La subdivision locale partage les milieux d'arêtes entre les triangles voisins. Le moteur écarte les déplacements qui risquent d'inverser ou d'effondrer un triangle.

Le réglage des contacts cherche à réduire l'écart de profondeur avec le support sous chaque insert, en limitant la correction à 52 % de l'épaisseur initiale et à fit_px. Les centres des pixels servent à l'ajustement. Une seconde grille décalée de (0,27, 0,31) pixel sert à décider si la correction est retenue. La mesure finale utilise un autre décalage de (−0,31, 0,17) pixel et les positions après sculpture. L'indice est une distance absolue moyenne selon la caméra, exprimée en pixels. Les échantillons sans intersection commune sont comptés à part. La vérification ne teste pas les collisions latérales, les auto-intersections, le jeu mécanique ou les tolérances de fabrication.

## Sorties de la branche

Le manifeste volume.json conserve les empreintes des entrées, les caméras, l'étude et son historique. summary.art contient les contrôles additionnels.

| Ressource | Contenu |
|---|---|
| model.glb | Assemblage texturé avec un nœud par pièce |
| surface.ply et parts/*.ply | Support et pièces séparées dans le même repère. Les identifiants de pièce et de vue commencent à 1. Une vue 0 indique une face sans texture attribuée |
| curves.json | Pour chaque geste, points 2D et 3D échantillonnés sur la première surface visible, indice le long du tracé, normale en pixels, contraste et variation de profondeur. Les points sans paire de profondeurs peuvent être absents |
| guides.png | Indice du geste dominant à partir de 1, zéro hors des profils |
| delta.png | Variation nette vers la caméra de la scène entière, PNG16. Décoder par (valeur − 32 768) / 4 096 en pixels, zéro sans comparaison. Les amplitudes au-delà de huit pixels sont saturées |
| edits.png | Turquoise dans les profils, doré pour un déplacement positif ailleurs, bleu pour un déplacement négatif ailleurs |
| contact.png | Écart initial en vert, final en rouge, intensité de 120 par pixel d'écart avec saturation. Bleu à 30 sur les mesures disponibles |
| summary.art.contact | Mesures finales agrégées. Lire parts[].final_check pour les résultats finaux individuels, le niveau supérieur des entrées individuelles concerne la grille de décision |
| summary.art.support et ornaments | Activité et topologie du support et des autres pièces. roughness_px mesure la déviation moyenne à la surface locale sur les sommets admissibles avant et après le seul lissage |
| summary.art.strokes | Échantillons du tracé dont le contraste atteint au moins 12 sur 255, et nombre de points dont le relief net dépasse 0,1 pixel |
| summary.checks | Accord des silhouettes de 0.5, 0.6 et 0.7 avec deux vues de contrôle dans iou_before, iou_volume et iou_after. La fusion initiale a déjà utilisé ces vues |

Les sorties layers et anchor sont décrites dans le [guide des volumes](volume.md). Le compteur lost_supported_rays désigne les pixels qui perdent toutes leurs séparations appuyées. Une valeur nulle ne valide pas la forme physique des cavités.

Les quatre études de la version 0.8 activent seat_px à 1,5. Pour retrouver les résultats 0.7, omettre ce champ dans une copie de chaque étude. Les cartes de contact comparent toujours le résultat final à la géométrie avant tout ajustement. Les champs seat de chaque insert isolent la dernière étape.

## Contrôles et comparateur

Exécuter `cargo test --release --locked`. Pour le test ONNX optionnel, configurer [l'adaptateur](phase1.md) et ajouter `-- --include-ignored`. Voir [ADR 0008](decisions/0008-guided-sculpt.md). Le générateur facultatif du comparateur des quatre études utilise Python et Pillow avec prise en charge WebP. Le HTML produit peut être consulté seul.

```sh
python reports/sculpt_report.py ../Phase1-HQ/projets ../Phase4/projets ../Phase5/projets ../Phase5/sculpture.html
```

## Vérifier les intersections après export

`overlap.v1` analyse les pièces exportées par `sculpt.v1`. Une IA peut s'en servir pour classer les contacts à examiner avant une retouche. Le calcul est indépendant des cartes de profondeur d'origine. Le dossier parent doit contenir le manifeste, les éléments d'assemblage et les fichiers référencés avec leurs empreintes intactes. Le support doit être le dernier nœud de la liste des pièces.

```sh
target/release/vre overlap ../Phase5/projets/cube ../Phase5/nouveau-controle
target/release/vre piece ../Phase5/nouveau-controle arc-droit
```

Le contrôle exige un dossier de sortie inexistant dans un répertoire existant. Il vérifie les empreintes des fichiers du parent, lit les PLY binaires VRE, puis écrit un rapport et trois aperçus dans une transaction. Une annulation ou une erreur empêche la publication de la sortie. Supprimer le seul dossier de contrôle pour annuler. Le modèle reste intact. Le contrôle accepte au plus 25 pièces, cinq millions de triangles par scène et trois millions de sommets par fichier. Les coordonnées doivent être finies et comprises entre −4 et 4 hauteurs de cadre. Les indices invalides, les volumes signés non positifs, les projections au-delà de cinq millions de pixels ou de seize millions d'impacts par vue entraînent une erreur JSON.

`piece` consulte uniquement le rapport existant. Le second argument est l'identifiant exact de la pièce, de 1 à 64 caractères parmi les lettres ASCII, les chiffres, le tiret et le trait de soulignement. Une pièce inconnue, une opération incompatible ou un rapport supérieur à 2 Mo entraîne une erreur. La requête renvoie l'objet, son empreinte parent, la fiche de la pièce, les paramètres d'échantillonnage et les paires détectées qui la concernent. Elle ne modifie aucun fichier. Pour vérifier le rattachement au bon assemblage, comparer parent_sha256 à l'empreinte SHA-256 de volume.json. Relancer overlap pour vérifier les fichiers sources.

### Interpréter report.json

| Champ | Sens |
|---|---|
| asset, parent_sha256, operation | Identité du modèle, empreinte du manifeste parent et version du calcul |
| piece_count, pair_count, detected, three_axes | Pièces, combinaisons par deux, paires avec un intervalle commun, paires détectées sur les trois axes |
| pieces | Identifiants, indices de nœud GLB, sommets, triangles, bornes min et max, aire, part d'aire affectée à une vue de texture, volume signé |
| axes | Grilles orthographiques front, right et top relatives à la caméra de référence. Les volumes échantillonnés suivent l'ordre de pieces. rejected_part_rays dénombre les rayons de pièce dont la séquence ne se referme pas correctement ou atteint 128 impacts |
| pairs | Paires détectées, classées par fraction_smaller décroissante. Chaque entrée donne ses deux identifiants a et b, axes_seen et la moyenne mean_volume des trois intégrales, zéros compris |
| pairs[].axes | Par direction, volume estimé, nombre de segments communs, plus grande épaisseur commune peak_px et milieu du segment correspondant witness en XYZ, ou null en l'absence de segment |

Le repère direct du modèle a Y vers le haut et la hauteur du cadre pour unité. L'aire et le volume utilisent cette unité au carré et au cube. Le rapport fraction_smaller divise la moyenne estimée par le volume signé de la plus petite pièce. Il peut varier avec la grille. Les mesures par paire ne s'additionnent pas pour déterminer un volume total occupé. La fraction d'aire associée à une texture ne certifie pas la fidélité de la texture.

Les vues utilisent 1,5 échantillon par pixel de référence dans chaque dimension et un décalage déterministe de (0,173, 0,319) sur leur grille. On croise les intervalles intérieurs de deux pièces en conservant les vides. Les longueurs au plus égales à 0,00001 hauteur de cadre sont ignorées. La somme des longueurs multipliée par l'aire d'une cellule estime le volume commun. Sur chaque PNG, le jaune désigne une épaisseur commune inférieure à un pixel de référence et le rouge une épaisseur supérieure ou égale à un pixel. La couleur signale le maximum traversé sur tout le rayon, y compris derrière la première surface. Un contact très oblique peut produire une longue traversée. Cette longueur ne donne pas une distance de déplacement recommandée.

Les trois vues proviennent des mêmes géométries reconstruites. Un signal dans les trois directions peut concerner des régions distinctes de la même paire. Des contacts intentionnels, des défauts de reconstruction et des incertitudes de discrétisation peuvent tous produire des signaux. Les intersections très fines peuvent passer entre les rayons. Le contrôle ne certifie ni l'absence d'auto-intersections ni l'aptitude à la fabrication.

### Contrôles externes facultatifs

Pour les quatre études, Pillow avec DejaVu Sans permet de produire une planche récapitulative. Le second script compare les témoins aux GLB importés dans Blender. Pour chaque pièce, au moins deux des trois rayons obliques issus du point doivent rencontrer en premier une face orientée vers la sortie. Ce contrôle suppose des surfaces fermées et correctement orientées.

```sh
python reports/overlap_report.py ../Phase5/controles
blender -b --factory-startup --python-exit-code 1 --python reports/check_witnesses.py -- ../Phase5
```
