# VRE 0.6 · Volumes locaux et coupes

L'opération Rust `vre::components::volume::build` permet à un agent de tester une hypothèse de séparation à l'intérieur d'une pièce. Les rayons sont réévalués sur le maillage final. Les vides restent des hypothèses géométriques. Les unités sont relatives à la hauteur du cadre de référence.

## Utilisation

Compiler depuis VRE avec Rust 1.88 ou ultérieur. Les deux répertoires d'entrée sont les projets issus de [la fusion](hq.md) et de [l'assemblage](refine.md). Les quatre études de volumes/ ciblent body et utilisent un pas de deux pixels. Les exemples livrés correspondent aux assemblages 0.5 calculés avec le mode cpu. Le calcul de volume seul utilise les cartes enregistrées.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
vre volume ../Phase1-HQ/projets/pavillon ../Phase3/projets/pavillon volumes/pavillon.json essai
vre inspect essai
vre point essai 0 730 342
```

Le dernier exemple retrouve deux intervalles sur le support du pavillon. Les trames 134, 153, 159 et 165 placent le quart, la moitié et les trois quarts du vide dans le fond. L'écart relatif vaut environ 0,0412. Le test porte sur les mêmes silhouettes que la reconstruction et ne démontre aucune dimension physique.

## Entrées et limites

`vre volume PROJECT ASSEMBLY SETTINGS NEW_DIR` valide les deux manifestes et leurs maillages, les empreintes des cartes de l'assemblage et le lien au projet tsdf.v1. Les masques auxiliaires sont identifiés par leurs empreintes au moment de ce calcul. Le fichier SETTINGS contient au maximum 4 Kio et quatre champs obligatoires, sans valeur implicite.

```json
{"part":"body","step_px":2,"votes":3,"margin_px":3.0}
```

| Champ | Sens |
|---|---|
| part | ID stable du support body ou d'une pièce traversante. Les inserts sont exclus |
| step_px | Entier de 1 à 8. Taille du voxel en pixels de référence. Le pas en profondeur vaut step_px divisé par la hauteur |
| votes | Entier de 2 à 5. Nombre de silhouettes distinctes qui doivent contredire un point |
| margin_px | Nombre de 0 à 20. Marge de tolérance au-delà du contour, dans chaque vue |

La grille locale est limitée à 55 millions d'échantillons, les entrées à 65 millions de pixels cumulés et le maillage intermédiaire à 1,5 million de sommets. Augmenter le pas en cas de dépassement. Les vues hors cadre ne votent pas. Le moteur écarte les angles à moins d'environ 10° de l'axe frontal ou arrière et espace les directions retenues d'au moins 7°. Il réserve jusqu'à deux vues absentes des textures initiales pour comparer la silhouette de l'assemblage complet. Le nombre d'angles admissibles doit atteindre votes.

L'opération produit un aperçu et une scène indépendante dans un nouveau dossier dont le parent existe. La publication par renommage intervient après calcul. Les parents restent intacts. Ctrl+C annule aux points de contrôle. Pour revenir en arrière, reprendre l'assemblage précédent. En cas d'identité incompatible, de topologie invalide, de données absentes ou de résolution excessive, la CLI retourne une erreur JSON. Les requêtes inspect et point sont en lecture seule et contrôlent les empreintes des six fichiers de résultat.

## Géométrie

La profondeur frontale du support sous un insert est décalée de son épaisseur nominale. La grille s'étend jusqu'au dos estimé. Le moteur retient la distance signée au contour de rang votes, avec marge, pour retirer de la matière. La face de référence est prolongée jusqu'à deux échantillons solides consécutifs. En leur absence, une épaisseur de fermeture de quelques voxels est proposée dans l'enveloppe existante. Les vues peuvent être contradictoires. Les fins détails plus petits que le pas peuvent disparaître.

Les cellules ambiguës sont résolues avant extraction de la surface. Les éventails disjoints à un sommet sont séparés. Les coques de moins de 32 sommets ou d'environ 0,4 % des sommets et les coques de volume signé négatif sont écartées. Un lissage local précède les projections. Ce filtre privilégie les ouvertures accessibles depuis l'extérieur. Les cavités totalement closes restent indéterminées. Le module ne peut pas ajouter de matière hors de l'enveloppe de départ, ni décider à quel objet appartient un élément caché.

## Lire les résultats

| Fichier | Données |
|---|---|
| volume.json | Version, empreintes des parents, paramètres, caméras, liste des masques, historique et résumé. Les champs checks donnent les intersections sur union des silhouettes avant et après traitement |
| model.glb | Scène complète avec nœuds nommés, positions dans le repère du projet et textures projetées. Les zones sans vue attribuée sont grises |
| surface.ply | Maillage à sommets partagés de la seule pièce recalculée. Les propriétés des faces part_id et texture_view commencent à 1. La vue 0 indique une absence de texture |
| relief.png | Rendu de face sans texture de l'ensemble |
| layers.png | Noir hors pièce, ardoise pour une épaisseur, turquoise pour deux, menthe pour trois ou plus. Le turquoise et le menthe exigent au moins une séparation appuyée. L'ocre désigne des séparations sans cet appui et le rouge une ambiguïté |
| anchor.png | Échantillon de grille le plus proche avant extraction. 0 hors grille active, 85 face conservée, 170 prolongement jusqu'à la première bande compatible, 255 fermeture courte |
| layers.bin | Intervalles par pixel de la vue de départ avant tout recadrage de présentation |

Le fichier binaire se lit de gauche à droite puis de haut en bas. Chaque rayon commence par un octet de comptage. 0 signifie hors pièce et 255 ambigu, sans autre donnée. Pour chaque intervalle, deux float32 donnent l'entrée et la sortie suivies d'un entier u64. Les trois champs sont en petit-boutiste. Les bits de l'entier désignent, dans l'ordre des inputs ayant carving à true, les vues plaçant les trois échantillons de la séparation précédente dans le fond. Le premier entier vaut zéro. Une marge inférieure à un pas de grille est fusionnée lors de la lecture géométrique. Les rayons qui atteignent 128 intersections brutes ou dont les orientations se contredisent sont exclus. Un décalage de (0,03125, 0,046875) pixel évite les coïncidences exactes avec des parois parallèles.

`vre point DIR FRAME X Y` attend des entiers en pixels, origine en haut à gauche, avec le numéro de la trame d'ancrage. Il renvoie part, anchor_nearest, status et intervals. Chaque élément contient near, far, les deux points 3D entry et exit et l'éventuel preceding_gap. Les états sont inferred_intervals, outside_target et ambiguous. Consulter le projet 0.5 pour les autres pièces. Les statuts d'appui se rapportent uniquement aux trois échantillons de vide et ne garantissent pas la justesse des deux parois adjacentes.

Les 34 pièces conservées sur les quatre objets gardent leurs triangles. Les contacts après remaillage, les auto-intersections, les collisions et la fabrication restent à contrôler. Les images de contrôle ont déjà participé à la fusion du parent, et les essais ont servi au réglage du filtre. La comparaison de silhouette fournit un diagnostic interne.

## Vérification et présentation

Exécuter `cargo test --release --locked` et, pour inclure le test ONNX, configurer le modèle selon [le guide](phase1.md) et ajouter `-- --include-ignored`. Voir [ADR 0007](decisions/0007-local-volume.md).

La page de consultation est autonome. Son générateur facultatif utilise NumPy et Pillow et prend les quatre études livrées en entrée. Le graphique ajuste ses axes à chaque coupe. Les valeurs numériques donnent les écarts relatifs.

```sh
python reports/volume_report.py ../Phase1-HQ/projets ../Phase3/projets ../Phase4/projets ../Phase4/coupes.html
```
