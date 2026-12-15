# VRE · Reconstruire un objet en rotation

Pour la version 0.2, voir aussi [le calibrage automatique et la fusion de profondeur](phase1.md).

La reconstruction classique produit une base de travail 3D à partir d'une vidéo sur fond uni. Elle privilégie les volumes soutenus par plusieurs vues et conserve les images qui permettent de les corriger. Les reflets restent dans les textures projetées. La géométrie des gravures, les surfaces occultées et la séparation mécanique des pièces demandent encore une intervention artistique.

## Exécution

Rust 1.88 ou plus récent, Cargo, FFmpeg et ffprobe dans le PATH. Testé sous Linux sur CPU. Les tests vidéo utilisent aussi l'encodeur libx264rgb. Aucun service externe ni poids de modèle à télécharger pour l'exécution.

Depuis la racine du dépôt, avec la vidéo dans le dossier courant, exécuter les commandes suivantes.

```sh
cargo build --release --locked
cargo test --release --locked
target/release/vre --help
target/release/vre plan 352178857_1797280111598522.mp4 examples/pendentif.json
target/release/vre reconstruct 352178857_1797280111598522.mp4 pendentif.vre examples/pendentif.json
target/release/vre inspect pendentif.vre
target/release/vre point pendentif.vre 0 960 453
```

Pour les projets livrés, remplacer `pendentif.vre` par le chemin du répertoire `projets/pendentif`. La requête au centre de la pierre renvoie la sélection `cabochon`, dix vues compatibles en visibilité et un poids stéréo nul. L'agent sait ainsi où se trouve la pierre et quelles preuves manquent pour sculpter ses facettes.

### Les quatre vidéos

Les angles sont des estimations manuelles, ajustées localement par le programme. Changer les repères si le montage ou la cadence changent.

| Source | Recette | Hypothèse de travail |
|---|---|---|
| 482990136_1797280043803526.mp4 | [bastet](../examples/bastet.json) | Rotation vers la droite, axe décentré, trois zones de travail |
| 352178857_1797280111598522.mp4 | [pendentif](../examples/pendentif.json) | Rotation vers la gauche, profil mince, quatre zones |
| 561066640_1797280089474488.mp4 | [pavillon](../examples/pavillon.json) | Légère plongée, feuilles et cascades instables |
| gemini_generated_video_7eed9239.mp4 | [cube](../examples/cube.json) | Demi-tour supposé entre faces semblables, partie cachée incertaine, reflet coupé |

### Contrat des opérations v1

La bibliothèque Rust expose `Settings`, `Region`, `plan`, `reconstruct`, `inspect`, `point` et un type d'erreur commun. La CLI renvoie un objet JSON sur stdout ou une erreur JSON sur stderr avec un code non nul. FFmpeg peut aussi émettre ses diagnostics sur stderr. Les opérations de lecture ne modifient rien et ne nécessitent aucune annulation.

| Commande | Préconditions et résultat |
|---|---|
| `plan VIDEO [CONFIG]` | Lit les métadonnées et valide la recette. Retourne les couples image/angle initiaux, le coût en échantillons de grille et les hypothèses. Aucune image décodée, aucun dossier créé. |
| `reconstruct VIDEO NEW_DIR [CONFIG]` | Crée une révision complète dans un nouveau dossier dont le parent existe. Retourne le résumé. Un aperçu basse résolution se fait avec une recette réduite dans un autre dossier. Ctrl+C demande une annulation coopérative aux points de contrôle. Le décodage d'une image ou une écriture en cours peut prendre du temps. |
| `inspect DIR` | Lit le manifeste, vérifie la version, les paramètres, le nombre de vues et les empreintes des deux maillages. Retourne le résumé, les compteurs par pièce, les erreurs de topologie et les avertissements. Les PNG ne sont pas signés. |
| `point DIR FRAME X Y` | FRAME est le numéro d'image vidéo échantillonné. X et Y sont des indices entiers de pixel dans la vue redimensionnée. Retourne `background` ou un point relatif inféré, sa normale, sa pièce, son image de texture, sa visibilité et le poids du raffinement. Une vue absente ou un pixel hors champ déclenche une erreur. |

L'entrée vidéo reste intacte. La publication renomme un dossier de préparation voisin une fois le projet complet. En cas d'échec ordinaire, le programme retire sa préparation. Un arrêt brutal peut laisser un dossier caché `.vre-*.tmp`. Pour revenir à l'état antérieur, conserver l'ancien dossier et écarter la nouvelle révision. Chaque projet commence avec `scene-1`, `op-1` et `video-1`, locaux au projet. L'historique contient la recette rejouable et le SHA-256 de la vidéo. La v1 rejette les versions inconnues. Il n'existe pas encore de migration antérieure.

## Configuration JSON

Les champs absents prennent les valeurs de `vre --help`. Les champs inconnus sont refusés. La CLI limite la recette à 64 Kio. Les identifiants utilisent 1 à 64 caractères ASCII parmi lettres, chiffres, tiret et soulignement. `body` est réservé.

| Champ | Défaut | Domaine et interprétation |
|---|---|---|
| name | subject | ID de l'objet |
| grid | 176 | 48 à 352 échantillons par axe sur un cube de côté 1,16. Mémoire croissante au cube |
| height | 720 | 128 à 1080 pixels. Largeur proportionnelle |
| views | 24 | 8 à 48 vues, réparties en angle |
| anchors | [] | Vide suppose un tour uniforme positif. Sinon 2 à 128 couples [image, degrés] strictement monotones. Images entières de 0 à 99999 dans la vidéo. Angles de −360 à 360 et amplitude de 150 à 360 degrés. Le signe positif déplace le devant de l'objet vers la droite. |
| center | [0.5, 0.5] | Centre de rotation initial en fractions largeur et hauteur, chacune entre 0,1 et 0,9 |
| elevation | 0 | De −40 à 40 degrés, positif en plongée |
| align | true | Ajuste horizontalement le centre de chaque vue et son angle sur deux enveloppes provisoires. Écart limité à 4 % de la hauteur et 5° maximum |
| threshold | 38 | 1 à 255, différence RGB maximale avec le fond estimé sur les deux bords de chaque ligne |
| closing | 2 | Rayon de fermeture du masque en pixels, de 0 à 12. Augmenter avec prudence sur les ornements ajourés |
| solid_rows | false | Relie les extrémités de chaque ligne du masque. Réserver aux objets pleins |
| floor_y | 1 | Entre 0,2 et 1, fraction verticale à partir de laquelle le reflet est ignoré |
| trim | 1 | Entre 0 et la partie entière de views/6. Nombre de silhouettes contradictoires tolérées par échantillon |
| stereo | true | Recherche locale de correspondances photométriques entre trois vues |
| parts | [] | Jusqu'à 32 boîtes avec id unique et min/max XYZ dans [−1, 1]. Un contour facultatif `outline_xy` de 3 à 128 couples [X,Y] dans [−1, 1] limite la sélection à l’intérieur du polygone selon la règle pair-impair. Le centre du triangle décide de l'affectation. La première boîte qui le contient gagne, le reste va dans body |

Le flux attendu est un MP4 local à cadence constante, sans métadonnées de rotation à appliquer, avec nombre d'images déclaré (8 à 100 000), de 1 à 240 images/s, dimensions de 16 à 8192 pixels, rapport largeur/hauteur de 0,5 à 2,5. Les temps utilisent la cadence moyenne. Réserver les 5 % de chaque bord latéral au fond. Le sujet doit rester entier, tenir dans le volume et tourner autour d'un axe vertical fixe. Les panoramas équirectangulaires et les mouvements de caméra libres demanderaient un autre modèle. Sur une machine limitée, commencer avec 12 vues, height 360 et grid 96. La surface brute est limitée à 1,5 million de sommets.

## Lire les preuves et reprendre la géométrie

- `project.json` décrit les sources, les caméras, les sélections et l'opération. Les identifiants `frame-NNNNNN` reprennent l'index vidéo à partir de zéro.
- `surface.ply` conserve les sommets partagés, les normales, le drapeau binaire `stereo_match` par sommet et les propriétés `part_id` et `texture_view` par triangle. Certains éditeurs ignorent les propriétés personnalisées.
- `model.glb` contient des nœuds nommés, les textures PNG embarquées et les UV issus de la projection. Les matériaux non éclairés gardent l'apparence vidéo. Le gris marque une face sans source de couleur exploitable. Les découpes aux limites des matériaux et pièces dédoublent des sommets. Les sélections n'ont ni surfaces de fermeture ni assemblages mécaniques.
- Dans chaque vue, `source.png` est l'observation rééchantillonnée et `mask.png` son détourage estimé. `preview.png` est le rendu CPU du maillage avec échantillonnage au pixel le plus proche. Un lecteur GLB peut filtrer la texture différemment.
- `depth.png` est un tampon de profondeur du maillage en niveaux de gris 16 bits. Le code 0 désigne le fond, les autres valeurs se divisent par 20 000. La profondeur augmente en s'éloignant. Une unité vaut la hauteur de l'image dans la projection orthographique. Aucun étalonnage métrique.
- `normal.png` encode XYZ monde par RGB divisé par 127,5 puis décalé de −1. `support.png` compte les caméras dont le masque, l'orientation et la visibilité sont compatibles. `stereo.png` code de 0 à 255 l'interpolation des indicateurs de correspondances acceptées. Ces deux mesures sont des indices distincts, sans probabilité calibrée.
- `part.png` et `texture_view.png` indexent à partir de 1 les tableaux `summary.parts` et `views`. Le 0 marque le fond ou l'absence de texture.

Le repère direct a Y vers le haut et Z vers la caméra à l'angle nul sans plongée. Les centres des pixels commencent en haut à gauche à (0,0). Pour retrouver un point avec la hauteur H, utiliser la formule suivante.

```text
P = right * (x - cx) / H - up * (y - cy) / H + toward_eye * (1.5 - depth)
```

## Validation et limites

Le moteur calcule des distances signées aux silhouettes, rejette localement les observations les plus contradictoires puis extrait une surface par Surface Nets. Un filtre réduit les fragments et les ambiguïtés de grille. Le raffinement stéréo compare des fenêtres tangentes de 5 × 5 en corrélation normalisée centrée. Les deux vues voisines doivent améliorer le score initial et s'accorder sur le déplacement. Le déplacement régularisé est borné. Les vues peu texturées, spéculaires ou incohérentes produisent peu de correspondances. La profondeur reste alors principalement celle de l'enveloppe des silhouettes.

`mean_mask_iou` est la moyenne des intersections sur unions entre masques d'entrée et silhouettes reprojetées des mêmes vues. Le score dépend du détourage et ne mesure ni les gravures, ni les creux, ni l'erreur en millimètres. La topologie compte les arêtes d'incidence différente de deux et les triangles quasi dégénérés avant séparation des matériaux. Elle ne certifie pas l'absence d'auto-intersections, la continuité des sommets ou l'imprimabilité.

Si la superposition est faible, examiner le masque et les poses des vues de plus faible IoU. En cas de doublons lors de l'échantillonnage, réduire le nombre de vues. En cas de trous, contrôler les images opposées, le seuil et l'axe avant de relever trim. Des vues supplémentaires en plongée, en contre-plongée et des gros plans sous lumière diffuse aideraient une future étape d'auteur. La présente version n'intègre pas automatiquement ces prises supplémentaires.

Les tests vérifient les poses, la projection inverse, les distances signées, les ambiguïtés de grille, un plan texturé à profondeur connue et le rejet d'un aplat. Ils reconstruisent aussi une vidéo synthétique d'ellipsoïde, avec IoU supérieure à 0,965 et erreur centrale inférieure à 0,015 unité sur trois vues. Ils couvrent l'historique, les erreurs, l'annulation initiale, les écritures et les versions inconnues.
