# VRE 0.2 · De la vidéo aux reliefs

Le moteur Rust estime la vitesse et le sens de rotation, construit une enveloppe par silhouettes et confronte cette surface aux prédictions de Depth Anything V2 Small. Une vue pouvant être trompeuse, les surfaces monoculaires détaillées restent consultables séparément. La géométrie partagée ne reçoit que des déplacements locaux soutenus par plusieurs vues.

## Démarrer

Les [conditions de prise de vue et paramètres classiques](turntable.md) restent valides. Une rotation monotone autour d’un axe vertical sur fond uniforme est nécessaire. L’étendue de rotation est une donnée d’entrée. L’axe, le centre initial et l’élévation restent des hypothèses. Le calibrage proposé ne récupère pas les paramètres physiques d’un objectif ni une trajectoire libre.

Environnement testé sous Linux x86-64, Rust 1.100, FFmpeg, Python 3.12 et deux cœurs CPU. Depuis le dépôt, compiler la CLI. Les commandes de calibrage, de reconstruction classique et de fusion de prédictions déjà calculées ne nécessitent ni Python ni modèle.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
vre --help
```

Pour produire de nouvelles prédictions, préparer le moteur ONNX dans un environnement local. Le modèle pèse environ 99 Mo. Les vidéos restent sur la machine. Le téléchargement des poids et des dépendances est la seule étape utilisant Internet.

```sh
python3 -m venv .venv
export VRE_PYTHON="$PWD/.venv/bin/python"
"$VRE_PYTHON" -m pip install -r workers/vision/requirements.txt
mkdir -p models
export VRE_DEPTH_MODEL="$PWD/models/depth-anything-v2-small.onnx"
curl -fL --retry 2 -o "$VRE_DEPTH_MODEL" https://huggingface.co/onnx-community/depth-anything-v2-small/resolve/4472b7362082ad9968fee890ca0f1e5aca36b93d/onnx/model.onnx
```

VRE contrôle le SHA-256 avant exécution. La [conversion ONNX](https://huggingface.co/onnx-community/depth-anything-v2-small) est publiée sous Apache-2.0. Pour essayer CUDA sur une machine compatible, installer onnxruntime-gpu à la place du paquet CPU avec les versions CUDA et cuDNN correspondantes. Le mode cuda exige le fournisseur CUDA à l’initialisation. Seule l’inférence peut utiliser cette accélération. Le calcul géométrique reste sur CPU. CUDA n’a pas été testé ici.

## Reproduire les résultats

Exemple avec le pendentif. Chaque sortie doit être un nouveau dossier dont le parent existe. Les réglages fournis incluent les repères angulaires manuels, retenus pour les quatre projets livrés. L’ordre des commandes détermine quelles étapes sont nécessaires.

```sh
VIDEO=352178857_1797280111598522.mp4
vre plan "$VIDEO" examples/pendentif.json
vre depth "$VIDEO" estimation cpu examples/pendentif.json
vre fuse "$VIDEO" estimation pendentif-fusion
vre inspect pendentif-fusion
vre point pendentif-fusion 0 960 453
```

Avec l’archive complète, remplacer `estimation` dans la commande fuse par le dossier `predictions/pendentif` extrait de l’archive. Cela évite de relancer ONNX. La même vidéo et un décodage identique sont nécessaires, car le SHA-256 des pixels doit correspondre. Pour une simple consultation, ouvrir `projets/pendentif/model.glb` ou interroger le projet livré directement sans MP4.

Pour une nouvelle vidéo, commencer avec le calibrage temporel. Choisir 180 pour un demi-tour et 360 pour un tour. Une recette facultative sans repères peut ajuster le détourage, les pièces, la résolution ou le centre initial. Les fichiers de calibrage de l’archive sont aussi réutilisables.

```sh
vre calibrate objet.mp4 360 > mouvement.json
vre plan objet.mp4 mouvement.json
vre reconstruct objet.mp4 controle mouvement.json
vre depth objet.mp4 observations cpu mouvement.json
vre fuse objet.mp4 observations objet-fusion
```

## Opérations et erreurs

Chaque commande renvoie un objet JSON. Les écritures passent par un dossier temporaire puis un renommage. Ctrl+C annule la tâche aux points de contrôle et interrompt le processus d’inférence. Pour revenir en arrière, reprendre le projet précédent. Un aperçu moins coûteux utilise une recette avec 12 vues, height 360 et grid 96. La résolution d’inférence reste fixe.

- **calibrate VIDEO DEGREES [CONFIG]** lit jusqu’à 121 images de hauteur 196 px. Il compare des fenêtres texturées de 5 × 5 pixels, intègre leur mouvement horizontal et estime la direction. Les pauses contribuent très peu à la courbe. Pour les objets minces, deux minima de largeur peuvent servir de repères de profil. L’amplitude est comprise entre 150 et 360 degrés. Le résultat `calibrate.v1` contient `settings`, `frame_yaw`, les mesures par intervalle, les diagnostics et le SHA-256 de la vidéo. La commande seule ne crée aucun fichier. Les repères manuels existants sont refusés pour prévenir une substitution accidentelle. Si le sujet est lisse, change de sens ou présente des faces identiques, contrôler la courbe et fournir des repères manuels au besoin.
- **depth VIDEO NEW_DIR cpu|cuda [CONFIG]** décode les vues, enregistre les prédictions et le manifeste `depth.json` de type `depth.v1`. Une erreur de modèle, un fournisseur absent, une image invalide ou un délai de 900 s interrompt l’opération. Le moteur vérifie la taille des tenseurs, les valeurs finies, les bornes et le nombre d’images. La recette par défaut est celle de `vre --help`.
- **fuse VIDEO DEPTH_DIR NEW_DIR** reprend la recette et les indices du lot de profondeur. Il revalide les empreintes, reconstruit le maillage initial, ajuste les cartes et publie le projet. Un lot incompatible est refusé. L’historique ajoute `op-2` et `fuse.v1`. Les anciens projets sans prédictions restent lisibles. Les groupes de faces sont recalculés à partir des mêmes régions spatiales.

Les recettes ne peuvent pas choisir de script externe. Les variables VRE_PYTHON et VRE_DEPTH_MODEL sont contrôlées par l’opérateur. Le code embarqué de l’adaptateur local est dans [workers/vision/depth.py](../workers/vision/depth.py). Les commandes traitent des fichiers locaux approuvés.

## Géométrie, données et incertitude

Le lot brut conserve une matrice 518 × 518 float32 en petit-boutiste par vue. Le champ crop décrit largeur, hauteur, bord gauche, bord haut et côté du carré d’entrée en pixels. Le recadrage couvre le sujet et peut ajouter du noir en dehors de l’image. La sortie ONNX est une proximité relative dont le sens et l’échelle diffèrent de la profondeur du maillage.

| Fichier par vue | Lecture |
|---|---|
| neural.png | Proximité monoculaire rééchantillonnée et masquée, PNG16, 0 hors sujet. Le code 1 représente raw_min et 65535 représente raw_max |
| alignment.json | Bornes brutes, pente, décalage, corrélation robuste, nombre d’échantillons et admissibilité |
| depth.png | Distance à la caméra calculée sur le maillage final. Diviser le PNG16 par 20 000, 0 pour le fond. Unité relative à la hauteur du cadre |
| fusion.png | Rouge pour le nombre interpolé de votes, vert pour le désaccord multiplié par 255, bleu pour le déplacement signé multiplié par 5000 et décalé de 128, saturé sur 8 bits. Ignorer le fond |
| neural-reference.ply | Surface ouverte colorée, prédite à partir d’une seule vue. Jusqu’à quatre références proches des axes principaux sont listées dans summary.fusion.references |

Pour chaque carte, une régression affine robuste ajuste la proximité au produit scalaire du point avec le vecteur vers la caméra. Une corrélation sous 0,35, une pente négative ou moins de 100 échantillons entraîne un rejet pour la fusion. Le modèle conserve les données brutes rejetées. Les normales, l’occultation, le masque et un voisinage projeté servent à isoler le relief local. Au moins trois vues compatibles, un accord majoritaire et un écart angulaire sont nécessaires. Les déplacements sont bornés par le pas de grille, atténués en limite de zone et annulés en cas de retournement ou d’écrasement de triangle. Les arêtes irrégulières et triangles dégénérés sont contrôlés séparément. Il reste possible d’avoir des auto-intersections ou des textures discontinues.

`summary.fusion.held_out_relief` réserve la prédiction neuronale de chaque cinquième image. Les valeurs sont des écarts absolus moyens entre la correction locale suggérée par la prédiction réservée et le déplacement normal, avant et après correction, sur les sommets effectivement déplacés et visibles. Les images participent toujours à la reconstruction de départ. Ce contrôle indique une cohérence avec le même réseau et ne prouve aucune précision métrique. Les vues réservées sont peu nombreuses. Les cartes de votes ne sont pas des probabilités.

## Vérification

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked
# Avec les variables ONNX définies plus haut
cargo test --release --locked -- --include-ignored
```

Le dernier test utilise le vrai modèle sur une vidéo synthétique, interroge un point, altère volontairement une prédiction temporaire et vérifie que la fusion refuse de publier un projet corrompu.
