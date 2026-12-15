# VRE 0.5 · Motifs et raffinement multivue

Les nouvelles opérations s’exécutent depuis la CLI et la bibliothèque Rust. Les [assemblages 0.4](components.md) restent lisibles. Les recettes d’origine sont dans recipes. Les expériences de cette version se trouvent dans experiments et contiennent les exemples de motifs, les contours des autres pièces et les réglages de présentation.

## Exemple sur le pendentif

Depuis le dépôt, avec le [projet parent de fusion](hq.md) extrait et Rust installé, lancer les commandes suivantes. Le modèle neuronal est facultatif pour cet essai.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
PARENT=../Phase1-HQ/projets/pendentif
vre patterns "$PARENT" experiments/pendentif.json
vre refine "$PARENT" experiments/pendentif.json essai cached
vre inspect essai
vre point essai 0 744 454
vre audit essai
vre compare "$PARENT" ../Phase2/projets/pendentif essai
```

La commande compare suppose que la version 0.4 est également extraite. Pour reproduire les calculs des quatre assemblages livrés, utiliser cpu à la place de cached, après [configuration du moteur ONNX](phase1.md). La version cuda dépend du fournisseur installé et reste à tester.

## Étude et détection

`vre patterns PROJECT STUDY` et `vre::components::patterns` prévisualisent les transformations proposées. Le résultat JSON de type patterns.v1 contient groups et la recette complète recipe. La commande lit les données du parent et n’écrit aucun fichier. Les repères ne sont pas modifiés.

Le fichier STUDY est limité à 128 Kio dans la CLI. Le champ recipe reprend le [contrat des pièces](components.md), avec la première occurrence de chaque motif. Le tableau patterns peut contenir de zéro à huit entrées. Le pavillon sert d’exemple sans symétrie imposée.

| Champ d’une entrée | Sens |
|---|---|
| seed | Identifiant unique d’une pièce présente dans recipe. La plus grande dimension de son rectangle doit mesurer de 6 à 384 pixels |
| kind | rotation teste les ordres 2 à 8. mirror teste la réflexion autour d’un axe vertical |
| pivot | Couple [x,y] dans la vue de départ, origine en haut à gauche. Pour mirror seule l’abscisse détermine l’axe |
| presentation | Tableau facultatif de couples id et explode pour les occurrences retrouvées dans l’ordre des transformations. Par défaut, le nom reçoit un suffixe numérique et la translation de la première pièce est reprise |

L’algorithme compare des échantillons de luminance de la pièce et de son voisinage par corrélation centrée normalisée. Il affine la position en deux passes jusqu’à 14 pixels par axe. Il conserve le plus grand ordre complet dont chaque copie atteint une corrélation de 0,44 et dont les centres sont suffisamment éloignés. Un exemple sans contraste ou sans copie admissible garde l’ordre 1. Les coefficients sont des scores de ressemblance. Ils ne donnent aucune probabilité sémantique. Les transformations conservent les trous du contour. Un identifiant en double, un contour hors cadre, une source incompatible ou plus de 24 pièces avant ajout du support déclenchent une erreur.

## Correction

`vre refine PROJECT STUDY NEW_DIR cached|cpu|cuda` et `vre::components::refine` appliquent les transformations et construisent un nouvel assemblage à partir du projet tsdf.v1. Le mode cached réutilise les cartes globales. Les deux autres modes relancent aussi l’inférence locale des pièces activées. Pour prévisualiser les contours, utiliser patterns. Pour vérifier le relief, ouvrir relief.png et exploded.png après un essai cached.

L’opération compare neuf profondeurs espacées de 1,5 pixel de hauteur de cadre. Pour chaque hypothèse, elle reprojette le point et mesure l’écart absolu à la profondeur de la caméra oblique, tronqué à 0,018 hauteur de cadre, ainsi qu’un écart de couleur borné. Les coefficients respectifs sont 3 200 et 0,075. Le moteur agrège les scores dans un voisinage de 5 × 5 pixels limité à la pièce. Deux vues admissibles sont nécessaires pour cette contribution. Un terme supplémentaire rapproche les reliefs des répétitions de couleur compatible. Une régularisation locale vise à préserver les arêtes. Le mouvement final reste inférieur ou égal au minimum de 0,003 hauteur de cadre et de deux pixels exprimés dans la même unité. La correction préserve le contact des inserts et la limite d’épaisseur des échantillons traversants.

La réponse JSON contient le résumé et refinement. Le manifeste assembly.json garde le schéma 1, la recette développée et une deuxième entrée d’historique refine.v1 avec l’étude initiale. La commande publie par renommage dans un dossier neuf. Les règles d’intégrité, d’annulation et les erreurs des assemblages restent applicables. Ctrl+C annule aux points de contrôle. Pour revenir en arrière, rouvrir l’assemblage antérieur. Pour modifier une proposition, éditer la recette développée de patterns.json et relancer components ou adapter l’étude puis relancer refine vers un autre dossier.

| Fichier supplémentaire | Contenu |
|---|---|
| patterns.json | Matrices par colonnes, translations en pixels, scores et recette développée |
| before.png | Profondeur avant correction locale, PNG16 divisé par 20 000 |
| changes.png | Correction signée, (code PNG16 − 32768) / 4 000 000. Zéro est réservé au fond |
| evidence.png | Rouge pour le nombre de vues admissibles, vert pour les copies compatibles, bleu pour le premier plan |

Les vues transférées et support.png décrivent la phase précédant la correction. Les commandes inspect et point contrôlent les empreintes des cartes supplémentaires. Le champ refinement de point contient le nombre de vues admissibles, le nombre de copies compatibles et le déplacement signé. Les échantillons décrivent le centre des cellules avant interpolation aux coins du maillage.

## Comparer deux versions

`vre compare PROJECT BEFORE AFTER` et `vre::components::compare` sont en lecture seule. Les deux assemblages doivent partager l’empreinte du projet parent et la vue de départ. Le rapport compare.v1 contient les empreintes, les mesures par vue, par pièce du second assemblage et au total. Il utilise les vues obliques absentes des deux assemblages avec un cosinus de direction dans [0,43, 0,98[. Il compare uniquement les pixels de face présents dans les deux versions dont les deux projections sont proches de la surface parente à 0,027 hauteur de cadre près. Une vue sans échantillon reçoit des erreurs nulles au sens JSON. Les deux mesures sont des écarts absolus moyens en hauteur de cadre pour la profondeur et sur 255 pour les canaux RGB. Les totaux sont pondérés par le nombre d’échantillons. Le champ mask_iou mesure le recouvrement des masques d’une même pièce, ou vaut null pour un nouvel identifiant.

Le champ refinement.held_out d’un projet compare la correction locale à sa propre entrée avant correction. Il se distingue du rapport compare.v1, qui compare les fichiers de deux assemblages indépendamment produits. Les vues de contrôle ont déjà servi à la surface parente. Elles ont également permis d’identifier la dégradation du premier essai photométrique pendant le développement. Ces essais ne constituent donc pas une validation externe. Les profils, le dos, les empilements de pièces et la précision physique relèvent des [limites de la représentation en couches](decisions/0006-patterns-and-local-depth.md).
