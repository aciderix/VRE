# VRE 0.4 · Atelier de reconstruction par composants

Cette opération expérimentale produit des pièces fermées guidées par des contours nommés. Elle vise une première base de travail éditable pour un agent. Elle conserve le projet de reconstruction initial. Les contours des quatre exemples ont été dessinés sur les vues de face. Les noms et les séparations relèvent donc d’un choix artistique.

## Exécuter un exemple

Compiler depuis la racine du dépôt. Le projet parent peut provenir de l’archive 0.3 ou être calculé avec [le guide de fusion](hq.md). Le mode cached utilise les cartes du parent sans Python. Les chemins de sortie doivent être neufs.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
PARENT=../Phase1-HQ/projets/pendentif
vre components "$PARENT" recipes/pendentif.json essai cached
vre inspect essai
vre point essai 0 960 453
```

Pour recalculer également le relief de chaque recadrage, suivre [l’installation ONNX](phase1.md), puis lancer la commande suivante.

```sh
vre components "$PARENT" recipes/pendentif.json pendentif-fin cpu
```

Le rendu sans texture est dans relief.png. Le fichier exploded.png permet d’inspecter les séparations. Pour visualiser les volumes en 3D, ouvrir model.glb puis exploded.glb. Les deux GLB emploient les mêmes sommets, triangles et UV. Chaque composant a son nœud. Les PLY fournissent les maillages à sommets partagés, sans les coupures introduites aux frontières des matériaux dans les GLB.

## Contrat de components.v1

`vre components PROJECT RECIPE NEW_DIR cached|cpu|cuda` utilise le même moteur que `vre::components::build`. L’entrée est un dossier de projet tsdf.v1 avec ses maillages et cartes, plus un fichier JSON de 128 Kio maximum dans la CLI. Les empreintes des maillages parents, la vidéo, l’objet et la référence doivent être compatibles. La vidéo elle-même peut rester hors ligne. Les deux modes d’inférence demandent VRE_DEPTH_MODEL et éventuellement VRE_PYTHON. CUDA reste à tester. L’aperçu cached correspond au même assemblage sans seconde inférence locale.

| Champ | Usage et bornes |
|---|---|
| asset, source_sha256 | Nom du sujet et empreinte de la vidéo du parent |
| frame | Indice de trame source retenu dans le parent. La carte neuronale doit avoir été acceptée |
| rounding | Fraction de hauteur du cadre de 0 à 0,25. Atténue l’épaisseur côté dos près du contour. Par défaut 0 |
| clip | Polygone facultatif qui restreint le masque existant. Par défaut vide |
| fill_clip | Par défaut false. Si true, le polygone définit le masque complet. Les profondeurs manquantes sont interpolées depuis le voisinage et marquées dans le canal rouge de completion.png. Une extension sans support est refusée |
| pieces | 1 à 24 pièces. La première a priorité en cas de chevauchement. Le reste appartient au support body |
| id | Identifiant stable de 1 à 64 caractères alphanumériques ASCII, tiret ou souligné, unique et distinct de body et du sujet |
| outline, holes | Contour externe et jusqu’à huit exclusions facultatives, vides par défaut. Chaque polygone contient 3 à 128 couples [x,y] dans la vue décodée, origine en haut à gauche, coordonnées des centres de pixels |
| inset | Épaisseur nominale de l’insert entre 0,001 et 0,15 hauteur de cadre. Absence ou null pour une séparation traversante |
| max_thickness | Limite facultative de 0,006 à 1 hauteur de cadre, réservée aux pièces traversantes |
| detail | Gain de détail de 0 à 2. Zéro désactive le recadrage. Le mode cached ignore ce réglage |
| explode | Translation [x,y,z] de présentation dans le repère du projet, de −2 à 2 par axe. Y monte, +Z pointe vers la caméra à l’azimut zéro |

L’opération rejette une vue de plus de 700 000 pixels de premier plan ou une pièce de moins de 16 pixels après nettoyage. Réduire la hauteur lors du calcul du projet parent ou revoir les contours. Un échec de l’adaptateur, une empreinte incorrecte, des paramètres hors limites ou une topologie invalide interrompent la publication avec un diagnostic JSON. La sortie est créée par renommage après calcul, le parent du répertoire doit exister. Ctrl+C annule aux points de contrôle. Pour annuler une décision artistique, reprendre le projet précédent ou restaurer la recette et recalculer vers un autre répertoire.

## Lire les preuves

Le résumé JSON contient parts, view_count, removed_mask_pixels, evidence et warnings. Le fichier assembly.json conserve la recette, la provenance, les empreintes des cartes principales et l’historique. Dans chaque PLY, la face porte role et texture_view. Les rôles 0, 1, 2 et 3 désignent respectivement la face avant estimée, le contact conçu, le dos estimé et la paroi de fermeture. texture_view est l’indice dans inputs à partir de 1, ou zéro sans source. Le gris du GLB indique une surface sans texture attribuée.

Les étiquettes sont ajustées sur deux passages par vote local selon les couleurs et la distance. De petits fragments peuvent être réaffectés ou retirés. Le compteur connected_shells signale les îlots qui subsistent. Les images frame-NNNNNN-labels.png portent les identifiants transférés aux vues obliques. Un transfert requiert un écart de profondeur inférieur ou égal à 0,024 et un écart RGB absolu moyen inférieur ou égal à 42 sur 255. Les collisions sont résolues par profondeur. Les zones vides n’ont reçu aucune attribution.

Le moteur ajuste la profondeur neuronale de référence à la géométrie multivue à basse fréquence. En mode cpu ou cuda, il ajoute une correction de détail bornée issue d’une inférence 518 × 518 par pièce activée. Les matrices .f32 sont en petit-boutiste. Les poses obliques servent à corriger les écarts de profondeur compatibles. La vue opposée, si elle existe, fournit des échantillons de dos par reprojection du maillage parent. Les épaisseurs des inserts, les parois, les limites d’épaisseur et le raccord arrière restent des choix de reconstruction.

| Carte | Interprétation |
|---|---|
| part.png | Indice dans summary.parts à partir de 1, zéro hors objet |
| support.png | Nombre de vues obliques compatibles avec la projection de face. Ce compteur ne valide pas l’identité de la pièce |
| depth.png, rear.png | Profondeurs de face et de dos de l’ensemble, PNG16 divisé par 20 000, zéro hors objet |
| completion.png | Rouge si la profondeur de face du parent ou la prédiction de référence manque, vert si le dos a été complété ou ajusté, bleu sous un insert |

`vre inspect DIR` vérifie les empreintes des deux GLB, des PLY et des cinq cartes principales puis retourne le résumé. `vre point DIR FRAME X Y` accepte uniquement la vue de référence et les indices de pixels entiers de cette vue. Ces deux requêtes sont en lecture seule. La seconde fournit la pièce, le nœud, la position relative, le nombre de vues compatibles, les profondeurs et le contact conçu éventuel, ou background hors sujet. Les valeurs sont des échantillons aux centres des cellules avant interpolation aux coins du maillage.

## Limites de l’assemblage

Un rayon porte une seule épaisseur totale. Les contre-dépouilles, des pièces superposées séparées par du vide et des cavités latérales demandent une reconstruction supplémentaire. Le dos et le devant partagent la silhouette de référence. De petites ruptures de texture, des profils étirés ou une fragmentation résiduelle sont possibles. Les logements reprennent le relief avec un retrait nominal, sans jeu mécanique. Aucun ajustement physique ni impression directe n’est validé. Voir la [décision d’architecture](decisions/0005-component-layers.md).

Pour vérifier le code, utiliser `cargo test --release --locked` puis, avec le modèle ONNX configuré, `cargo test --release --locked -- --include-ignored`.

## Vérifier les contacts

La commande en lecture seule `vre audit ASSEMBLY` et la fonction Rust `vre::components::audit` contrôlent une sortie complète de components.v1. Exemple avec l’archive extraite et la CLI compilée dans le PATH.

```sh
vre audit projets/pendentif
```

Le contrôle commence par les empreintes vérifiées par inspect. Il lit exclusivement les maillages PLY binaires de VRE, avec des bornes de 12 millions de sommets ou triangles par pièce et de 2,8 millions de faces de contact au total. Il refuse les données non finies, les indices invalides, les triangles dégénérés, les arêtes sans paire de sens opposé et les volumes signés non positifs. Pour les faces de rôle 1, il compare les positions exactes après permutation cyclique. Chaque triangle d’un insert doit avoir un unique triangle de même position et d’orientation opposée sur une autre pièce.

La réponse audit.v1 fournit assembly_sha256, parts, contacts, matched_pairs et unchecked. Chaque lien contacts identifie les deux pièces et le nombre de triangles correspondants. Les volumes sont exprimés en unités de hauteur du cadre au cube. Le contrôle porte sur les assises des inserts. Les parois latérales, les collisions, les tolérances, la justesse visuelle et les dimensions physiques restent à examiner séparément. Les erreurs sont émises en JSON. Ctrl+C annule le contrôle. Aucun fichier n’est créé par la commande et aucune annulation de modification n’est nécessaire.
