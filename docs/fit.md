# VRE 0.12 · Ajuster et assembler le filigrane

La commande `vre fit SCULPT LAYER PLAN NEW_DIR` ajoute des ornements en conservant la sculpture texturée et la projection de face. L'opération Rust `vre::components::volume::fit::fit` prend un plan typé `Fit` et un témoin d'annulation. La sculpture doit être le parent exact de la couche [filigree.v1](filigree.md), avec ses maillages PLY, son GLB et son manifeste. Le calcul n'utilise ni inférence ni vidéo supplémentaire.

## Reproduire le pendentif

Extraire les dossiers projets des archives 0.10 et 0.11 dans Phase8 et Phase9 respectivement. Depuis le dépôt, utiliser une destination neuve.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
mkdir -p ajustements
vre fit ../Phase8/projets/pendentif ../Phase9/projets/pendentif fit/pendentif.json ajustements/pendentif
vre inspect ajustements/pendentif
vre detail ajustements/pendentif wire-volute-0-0
vre detail ajustements/pendentif rim-gap-956-71
```

Ouvrir [reports/fit.html](../reports/fit.html) localement avec un navigateur WebGL 2, puis sélectionner `ajustements/pendentif/assembled.glb`. La visionneuse est limitée au format GLB produit par VRE, avec textures intégrées. Les contrôles permettent de basculer entre le parent, le filigrane et leur superposition, de mettre en évidence les ajouts et de cadrer une pièce précise. La prévisualisation ne modifie aucun fichier.

## Paramètres

Le plan JSON de 4 Kio au maximum en ligne de commande possède cinq champs obligatoires, sans valeur implicite. Voir les [quatre plans](../fit/).

| Champ | Limites et rôle |
|---|---|
| `asset` | Identifiant du parent et de la couche, de 1 à 64 caractères ASCII parmi lettres, chiffres, tiret et soulignement |
| `clearance_px` | Jeu axial demandé de 0,02 à 2 px |
| `slope` | De 0 à 0,6 px de différence de translation par pixel de distance projetée entre centres voisins, distance plafonnée à 3 px. Zéro donne une translation rigide de chaque pièce |
| `max_lift_px` | Déplacement maximal de 0,1 à 96 px. Tout dépassement annule l'opération |
| `max_gap_p90_px` | Seuil de révision du jeu au 90e centile entre le jeu demandé et 32 px |

Un pixel axial représente une unité de scène divisée par la hauteur de l'image de référence. Les déplacements positifs vont vers la caméra. Le repère reste direct, Y vertical. L'échelle physique et la focale sont inconnues.

## Géométrie et incertitude

1. Vérifier les empreintes des parents, les identifiants, les dimensions et la disposition des exports. Utiliser uniquement des projets VRE locaux de confiance. La lecture du GLB est spécialisée pour les fichiers VRE intégrés sans transformation.
2. Projeter les triangles des ornements dans une grille de recherche de 2 px. Sur chaque paire candidate, évaluer la différence de profondeur aux sommets contenus et aux intersections des arêtes projetées. La différence est affine sur la zone commune. Les projections dégénérées ou presque parallèles restent une limite numérique.
3. Déduire une translation minimale par section. Chaque triangle impose sa borne aux deux sections concernées. Propager ces bornes dans le graphe des voisins et des passages entre pièces. Effectuer six passes de lissage en conservant les contraintes. Les coordonnées de face sont préservées à l'arrondi près.
4. Mesurer à nouveau le jeu axial sur la géométrie déplacée, avec une tolérance de 0,002 px. Contrôler aussi les croisements entre pièces de la couche et la dérive projetée. Les auto-intersections et les anciennes intersections internes au parent demandent des contrôles séparés.
5. Conserver au plus huit propositions d'appui par pièce à moins de 0,5 px au-delà du jeu demandé, espacées d'au moins douze sections. Les positions correspondent aux triangles proches de la section, dont les deux sections adjacentes peuvent partager un témoin. Une proposition n'ajoute aucune attache.

Le jeu par section correspond à la plus petite séparation axiale des triangles incidents avec la sculpture. Il ne représente ni la distance euclidienne minimale ni l'épaisseur des matériaux. Une zone très éloignée peut subsister malgré un minimum local faible. Le 90e centile utilise le rang supérieur des sections renseignées. Une pièce sans appui proche, avec une section sans support ou un centile trop élevé est conservée pour révision, hors de l'assemblage.

## Sorties et erreurs

- `assembled.glb` conserve le parent texturé, ses nœuds et ses images. Les ajouts admis sont des nœuds distincts en laiton de présentation. Les textures peuvent encore contenir les motifs sous les ajouts.
- `model.glb` et `parts/*.ply` contiennent tous les ajouts ajustés, y compris les propositions à revoir. Les identifiants sont stables. Les indices du champ `node` désignent la couche seule. Dans l'assemblage, utiliser les noms.
- `filigree.json` conserve la première opération et ajoute `fit.v1`, ses paramètres et l'empreinte du manifeste de départ. Le résumé expose `included`, `assembled_parts` et les diagnostics par pièce. `preview.png` conserve la carte des ouvertures de la référence.
- `vre inspect DIR` vérifie les sorties et retourne le résumé. `vre detail DIR ID` retourne la pièce ou l'ouverture. Le champ `detail.fit` contient les translations, les jeux par section, les indices de triangles PLY et les positions proposées sur chaque surface. `original_min_gap_px` peut être négatif lorsque la couche passe derrière la surface visible. Cette valeur ne mesure pas un volume d'intersection.
- Les décisions possibles sont `include`, `review_no_seat`, `review_incomplete_support` et `review_large_gap`. Les axes des fils sont mis à jour dans `knots`. Les parois conservent leurs rayons et précisent la profondeur par section dans `front_z_by_section`.

Les deux lectures sont sans effet de bord. Toute erreur d'intégrité, destination existante, absence totale de recouvrement d'une pièce, intersection entre ajouts ou limite de calcul dépassée produit une erreur JSON. Le budget est de cinq millions de triangles parents et un million de triangles ajoutés, dix millions d'entrées de grille et deux cents millions de visites par index. Ctrl+C annule aux points de contrôle. Le nouveau dossier est publié par renommage. Pour annuler, écarter cette sortie. Pour comparer une variante, repartir de la couche 0.11 d'origine. Le cumul de plusieurs ajustements est refusé.

## Mesures sur les quatre projets

Les plans d'étude utilisent un jeu de 0,12 px, une pente maximale de 0,55, une limite de translation de 64 px et un seuil au 90e centile de 10 px. Ce dernier critère est un choix artistique pour repérer les pièces trop éloignées du support. Le seuil ne correspond à aucune tolérance de fabrication.

| Actif | Paires avec le parent avant ajustement | Ajouts admis | Ajouts à revoir | Nœuds de maillage dans l'assemblage | Appuis proposés sur les ajouts admis |
|---|---:|---:|---:|---:|---:|
| Pendentif | 71 | 46 | 0 | 60 | 286 |
| Bastet | 5 | 2 | 3 | 9 | 16 |
| Pavillon | 2 | 2 | 0 | 7 | 12 |
| Cube | 3 | 3 | 0 | 15 | 24 |

Les trois parois de Bastet ont un jeu au 90e centile de 21,4 à 51,8 px. Les 53 ajouts retenus incluent les 51 fils et les deux parois du pendentif. La dérive maximale des sommets de face est inférieure à 0,001 px. Ce chiffre mesure la conservation de la projection initiale, sans établir la précision réelle de la reconstruction.

Pour contrôler les couches avec Blender 4.3 et relire les assemblages, choisir un fichier de rapport inexistant.

```sh
blender -b --python-exit-code 1 -P reports/check_filigree.py -- ajustements controle.json ../Phase8/projets
```

Le contrôle recherche les paires de surfaces en intersection entre ajouts et avec les parents. Il ne couvre ni l'inclusion totale, ni la résistance mécanique, ni les anciens conflits entre pièces du parent. L'étape suivante consiste à construire des liaisons et à revoir les zones de support ambiguës.
