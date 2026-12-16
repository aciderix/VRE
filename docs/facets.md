# VRE 0.13 · Profils et revers

La commande `facets` reconstruit des surfaces texturées depuis plusieurs angles de départ. Elle sert à examiner un détail du côté ou du dos, à retrouver les images qui le soutiennent et à identifier une pièce susceptible de le porter. Les sculptures [0.10](interpret.md) et les assemblages [0.12](fit.md) restent intacts.

## Reproduire une étude

Construire la CLI depuis la racine du dépôt. Utiliser le projet [TSDF 0.3](hq.md) avec ses dossiers d'images et la sculpture 0.10 avec ses PLY et son manifeste `volume.json`. Les deux doivent provenir du même projet. Dans cet exemple, les archives correspondantes sont extraites dans les dossiers voisins Phase1-HQ et Phase8.

```sh
cargo build --release --locked
mkdir -p etudes
target/release/vre facets ../Phase1-HQ/projets/pendentif ../Phase8/projets/pendentif facets/pendentif.json etudes/pendentif
target/release/vre inspect etudes/pendentif
target/release/vre strand etudes/pendentif s-144-4-11
target/release/vre point etudes/pendentif 144 760 384
```

Les trois lectures fonctionnent aussi sur les études déjà calculées, sans les projets parents. Le premier point de ce fragment du revers correspond au pixel (760, 384) de l'image 144. Le triangle candidat est le numéro 828180 du corps `body`. Les quatre images voisines sont 152, 135, 161 et 126.

L'API Rust expose `vre::components::volume::facets::{Facets, Facet, build, strand}`. Le [plan du pendentif](../facets/pendentif.json) illustre les champs obligatoires, sans valeurs implicites. Les plans JSON de la CLI sont limités à 16 Kio. Les champs inconnus sont refusés.

| Champ | Contrat |
|---|---|
| `asset`, `source_sha256` | Identifiant de la sculpture et empreinte de la vidéo du projet |
| `step_px` | Entier de 1 à 4, pas horizontal et vertical dans l'image source. Les quatre exemples utilisent 2 |
| `views` | De 1 à 6 références distinctes. Chaque entrée contient un `frame` entier présent dans le projet et un `id` unique, différent de `body` et du nom de la sculpture |
| Identifiants | De 1 à 64 lettres ASCII, chiffres, tirets ou traits de soulignement |

Les limites cumulées sont de 6,5 millions de cellules et 5 millions de triangles parents. Chaque vue exige quatre autres angles entre 8° et 45° de la référence, séparés d'au moins 6°. Les deux angles de recherche doivent rester à 32° ou moins. Le moteur privilégie des côtés opposés. Le champ `bracketed` signale si les deux angles encadrent la référence.

Une entrée incompatible, un manque d'angles, une grille excessive ou une surface sans triangles interrompt le calcul. La commande écrit un nouveau dossier et refuse une destination existante. Ctrl+C demande une annulation aux points de contrôle. Pour comparer des variantes, choisir un autre dossier. Retirer le dossier dérivé annule l'étude. Le résultat lui-même sert de prévisualisation.

## Du pixel au relief

1. Reprendre le masque et la profondeur TSDF de la référence. Les caméras sont orthographiques dans un repère direct, Y vers le haut. Une hauteur d'image vaut une unité relative. Pour un point P, la profondeur vaut `1.5 − dot(P, toward_eye)`. Un déplacement positif rapproche le point de la caméra.
2. Recaler localement chaque voisine par consensus de petits déplacements de motifs en luminance. Le champ interpolé reste fixe pendant la comparaison des profondeurs. Sur les deux premières images, chercher un pic de corrélation normalisée centrée sur des fenêtres tangentes de 5 × 5 échantillons, à ±14 pixels de profondeur. Écarter les motifs plats, ambigus ou masqués. Affiner les pics par interpolation parabolique.
3. Exiger deux scores d'au moins 0,76, un écart axial maximal de 2,5 pixels et quatre mesures cohérentes dans le voisinage 3 × 3, centre compris. Filtrer localement et borner la correction à ±4 pixels. La troisième image doit permettre les deux mesures, atteindre 0,58 et perdre au plus 0,01.
4. Réserver la quatrième voisine au contrôle de la proposition pour le secteur. Il faut au moins 64 paires mesurables, une corrélation moyenne finale d'au moins 0,35 et un gain moyen supérieur à 0,01. Sinon, toutes les profondeurs de cette vue reviennent à leur valeur initiale. Les diagnostics `insufficient_check`, `no_gain` et `weak_check` précisent le motif. Les seuils sont expérimentaux.
5. Projeter les pièces 0.10 et chercher le premier triangle visible. Garder une association candidate si sa profondeur est à 4 pixels au plus de la surface et que la pièce concurrente la plus proche reste au moins un pixel derrière. Conserver les lignes claires et sombres sur au moins quatre échantillons successifs corrigés, attribués à la même pièce, avec un saut axial maximal de 8 pixels. Un fragment peut correspondre à un reflet ou à un motif peint.
6. Trianguler les échantillons valides en évitant les écarts de profondeur supérieurs à 3,5 fois le pas. Les surfaces gardent leur texture d'origine et peuvent se chevaucher. Un échantillon isolé peut rester hors du maillage.

## Lire les résultats

- `facets.json` contient le schéma 1, l'opération `facets.v1`, le plan, les empreintes des parents et des sorties, les caméras, les empreintes des images et le bilan par vue. Les lectures contrôlent les empreintes des sorties. Les empreintes permettent de détecter une modification accidentelle.
- `model.glb` contient un nœud texturé par référence. Dans `surface.ply`, `part_id` et `texture_view` indiquent le rang de la référence dans le plan à partir de 1. Le champ par sommet `stereo_match` indique une correction retenue.
- `strands.json` contient les fragments. `strand` retourne la courbe, sa polarité, son rayon en pixels, la pièce candidate et les points avec pixel, position et indice de triangle à partir de zéro dans le PLY de la pièce. L'identifiant `s-image-chaîne-fragment` est local au calcul. Conserver les empreintes avec cet identifiant.
- `point` accepte les coordonnées entières de l'image source depuis le coin supérieur gauche et renvoie la cellule la plus proche. `projected` donne la projection géométrique et `registered_pixel` la projection corrigée dans l'image voisine. Les pics des deux recherches sont dans `peak_pixel`, `peak_delta_px` et `peak_score`. `proposed_px` conserve la proposition même en cas de rejet. Seul `delta_px` est appliqué. Un score absent indique que la comparaison manque.
- Dans chaque `frame-NNNNNN`, `depth.png` code la profondeur retenue sur 16 bits, à diviser par 20 000. Zéro indique une absence. Les grilles commencent au pixel (0, 0). `support.png` utilise les valeurs brutes 0 hors surface, 1 profondeur de départ, 2 conflit, 3 isolé, 4 correction retenue, 5 rejet local, 6 rejet du secteur.
- `samples.bin` contient 78 octets par cellule, ligne par ligne en petit-boutiste. Deux octets donnent l'état et le rang dans `owners` à partir de 1, avec zéro sans pièce. Un entier u32 donne le triangle. Les 18 nombres f32 suivants donnent la profondeur initiale, le déplacement proposé, deux couples déplacement et score de pic, les scores de contrôle avant et après proposition, quatre couples de décalage XY puis les deux scores du veto. Les paires de scores manquantes du contrôle ou du veto valent −2.

## Résultats sur les quatre vidéos

| Objet | Références acceptées | Échantillons ajustés | Fragments |
|---|---:|---:|---:|
| Bastet | 3 / 3 | 8 650 | 72 |
| Pendentif | 3 / 3 | 4 097 | 112 |
| Cube | 1 / 2 | 2 657 | 40 |
| Pavillon | 0 / 3 | 0 | 0 |

Sur 530 969 échantillons de surface, 15 404 ont été ajustés et 10 363 de ces derniers ont une pièce candidate. Les sept références retenues comptent 13 190 comparaisons sur l'angle de contrôle, avec 6 815 gains et 4 377 pertes de plus de 0,01. Les autres écarts sont plus faibles. Le dos du pendentif passe de 0,565 à 0,631 sur 3 667 comparaisons. Le profil du cube passe de 0,153 à 0,123 et conserve donc sa profondeur initiale. Le demi-tour du cube limite la couverture et les deux recherches du dos se font du même côté.

Les valeurs `check.before` et `check.after` comparent la proposition à la profondeur initiale, même en cas de rejet. Le gain est collectif. Une correction individuelle peut dégrader la ressemblance ou manquer de mesure sur la dernière vue. Cette vue participe au recalage local et peut avoir contribué au TSDF initial. La corrélation ne mesure aucune précision métrique. Les 224 fragments restent à raccorder entre les vues et à confronter à l'assemblage.

## Rapport et contrôle indépendant

Pour des projets de confiance, avec NumPy, Pillow et Blender 4.3, placer les études dans `etudes/<asset>` et utiliser les commandes suivantes.

```sh
python reports/facets_report.py ../Phase1-HQ/projets etudes profils.html
blender -b -t 2 --python-exit-code 1 -P reports/check_facets.py -- etudes controle.json
```

Le rapport autonome nécessite WebGL 2 et DecompressionStream. Le mode Relief utilise les normales du maillage. Le mode Confiance représente les décisions discrètes. Le rapport montre jusqu'à six exemples par vue. Le contrôle Blender vérifie les empreintes, les triangles et les coordonnées des deux formats, puis les orientations, les UV et les textures du GLB. Les surfaces sont ouvertes par conception.
