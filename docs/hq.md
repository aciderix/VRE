# VRE 0.3 · Fusion des reliefs

Cette étape expérimentale vise les objets qui tournent devant une caméra presque fixe sur fond uni. Les distances sont relatives à la hauteur du cadre. La focale, la taille physique et la rigidité du sujet restent inconnues. Le moteur Rust calcule la géométrie sur CPU. L’adaptateur Python utilise Depth Anything V2 Small pour les prédictions.

## Essai sur le pendentif

Suivre [l’installation de la CLI et du modèle](phase1.md). Depuis la racine du dépôt, avec vre dans le PATH et les variables VRE_PYTHON et VRE_DEPTH_MODEL définies pour les deux premières commandes de traitement, lancer les étapes suivantes.

```sh
VIDEO=352178857_1797280111598522.mp4
vre depth "$VIDEO" base cpu examples/pendentif.json
vre sharpen "$VIDEO" base fin cpu
vre tsdf "$VIDEO" fin scene
vre inspect scene
vre point scene 0 960 453
```

Avec les prédictions livrées, exécuter directement `vre tsdf "$VIDEO" predictions/pendentif scene` depuis le dossier extrait. Le MP4 d’origine et un décodage identique sont requis. Avec le projet livré, `vre point projets/pendentif 0 960 453` fonctionne sans vidéo, sans Python et sans poids. Les paramètres des quatre exemples contiennent des repères temporels manuels.

## Contrats

- `sharpen VIDEO DEPTH_DIR NEW_DIR cpu|cuda` accepte un lot depth.v1 vérifié. Chaque vue conserve son carré de recadrage et ses 518 × 518 valeurs. La commande sélectionne au plus une image par axe à 0, 90, 180 et 270 degrés, avec une similarité cosinus supérieure à 0,88. Elle produit un nouveau manifeste depth.v2, les données de base et une à quatre cartes frame-NNNNNN.detail.f32 de 1 036 × 1 036 valeurs float32 petit-boutistes. Le résultat JSON indique operation, frames et size. Le champ detail_run décrit la seconde inférence et identifie le manifeste parent par SHA-256. Le modèle est vérifié avant tout lancement. CUDA reste à tester.
- `tsdf VIDEO DEPTH_DIR NEW_DIR` accepte depth.v1 ou depth.v2. La commande réutilise la recette enregistrée, valide les empreintes des données et recalcule la surface initiale. La grille accepte 48 à 352 cellules par axe de calcul, les images de 128 à 1 080 pixels de haut et 8 à 48 vues suivant les [limites de la recette](turntable.md). Une base dépassant 650 000 triangles est refusée avant subdivision. Le JSON renvoyé est le résumé du projet. Les sorties comprennent project.json, model.glb, surface.ply et les dossiers frame-NNNNNN. L’historique ajoute op-2 de type tsdf.v1 et la provenance des prédictions au projet de schéma 1.
- Les deux opérations publient un répertoire neuf par renommage. Son parent doit exister. Une autre vidéo, une carte endommagée, un lot incompatible, un échec du modèle ou une destination existante déclenchent une erreur JSON. Ctrl+C annule aux points de contrôle. Pour revenir en arrière, rouvrir le projet précédent. Pour prévisualiser le cadrage, utiliser `vre plan`, puis `vre reconstruct` avec une recette allégée. On peut aussi lancer tsdf sur le lot v1 avant de payer le coût de la seconde inférence.

## Du signal à la surface

1. Les silhouettes fixent l’enveloppe et la stéréo ajuste une partie de la surface. Lorsque align est actif, chaque essai de pose réajuste une fonction affine de proximité sur cet objet. Les corrections supplémentaires sont bornées à 1,75 degré en azimut et 0,525 % de la hauteur d’image par axe. Le rapport camera_updates enregistre les corrections par vue. Il s’agit d’un ajustement local sous hypothèse orthographique.
2. La carte fine est ramenée à l’échelle de la carte de base. Si la corrélation robuste atteint 0,60, le moteur transfère les hautes fréquences en limitant leur poids aux contours. Sinon, il conserve la carte de base. Le champ map_size dans alignment.json tranche entre 518 et 1036. L’ajustement à la surface requiert ensuite 100 échantillons, une pente positive et une corrélation d’au moins 0,35.
3. Chaque triangle devient quatre triangles partageant leurs arêtes. Le moteur corrige la dérive lente des distances prédites, puis recherche le zéro d’une somme de distances projectives tronquées le long des normales lissées. La bande dépend de l’épaisseur estimée et s’étend au maximum à 4,1 % de la hauteur du cadre de chaque côté. Les vues principales reçoivent un poids initial multiplié par 18. L’angle, la visibilité et l’accord local le modulent. Une seule vue peut ainsi imposer un détail. Une pénalité protège les silhouettes et un contrôle local réduit les mouvements qui inverseraient ou écraseraient des triangles.
4. La topologie de départ limite les volumes récupérables. Des auto-intersections, des reflets transformés en relief, des faces sans texture ou des raccords visibles restent possibles. Les groupes de faces sont des sélections spatiales définies par la recette. Une pièce indépendante fermée demande un travail ultérieur.

## Lire les preuves

Les [cartes communes](phase1.md) restent disponibles. Les coordonnées de point sont les indices entiers de l’image décodée, origine en haut à gauche, avec le numéro de trame source. Dans un projet tsdf.v1, `point` expose aussi les champs suivants dans neural.

| Champ | Interprétation |
|---|---|
| primary | Identifiant de la vue la plus influente au sommet de plus grand poids barycentrique. Null en l’absence de contribution directe |
| primary_weight | Part du poids des vues détenue par cette image, de 0 à 1. Une valeur élevée indique une forte dépendance à une image |
| normal_offset | Déplacement signé après régularisation. Le code PNG16 de offset.png se décode par (code − 32768) / 500000. Le fond vaut 0 |
| inlier_views, conflict_weight | Votes et conflits interpolés à la proposition de déplacement, avant atténuation. Les votes comptent les vues de poids supérieur à 0,015 dont le résidu absolu est inférieur à 0,009. Deux résidus supérieurs à 0,017 en valeur absolue avec un poids supérieur à 0,04 signalent un conflit |

Dans influence.png, le rouge est l’indice de vue à partir de 1, le vert la part du poids multipliée par 255 et le bleu le masque de la surface. Le rouge vaut 0 sans source directe. Le lissage peut transmettre une petite correction à un voisin sans vote. Utiliser offset.png pour la précision, car le canal bleu de fusion.png sature. Les surfaces monoculaires ouvertes sont référencées dans summary.fusion.references.

## Vérification

Chaque cinquième carte neuronale est exclue de l’ajustement supplémentaire de la pose et du calcul des déplacements. Sur les sommets de base initialement visibles, suffisamment frontaux et de confiance suffisante, held_out_relief compare la proximité projetée avant et après correction à la prédiction réservée recalée localement. Les deux positions sont reprojetées séparément. Pour agréger les erreurs absolues moyennes, pondérer par samples et ignorer les entrées sans échantillon. Le point de départ est l’enveloppe avec stéréo éventuelle, distincte du résultat de fuse. Les silhouettes et la stéréo utilisent toujours les images réservées. Ce contrôle interne ne mesure ni la précision métrique ni la fidélité des parties cachées.

```sh
cargo test --locked --release
cargo test --locked --release -- --include-ignored
```

La deuxième commande exerce aussi les deux résolutions avec le modèle réel, sur CPU. Elle vérifie l’historique, la géométrie, les requêtes locales et le rejet de cartes corrompues.
