# VRE 0.9 · Découvrir, contrôler et sculpter des lignes

L'opération Rust `vre::components::volume::trace` permet à une IA de rechercher des détails à l'intérieur des pièces d'un [assemblage](components.md). La sortie est un ensemble de propositions réversibles avec un classement, des correspondances visuelles et une [étude de sculpture](sculpt.md) directement réutilisable. Le moteur accepte une étude sans aucun guide de départ.

## Essai

Depuis le dépôt, avec les dossiers parents de la fusion et de l'assemblage disponibles, utiliser des chemins de sortie neufs.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
P=../Phase1-HQ/projets/bastet
A=../Phase3/projets/bastet
vre trace "$P" "$A" studies/bastet.json recherche
vre feature recherche ridge-0227
vre sculpt "$P" "$A" recherche/study.json sculpture
vre inspect sculpture
vre overlap sculpture verification
```

Ouvrir preview.png avant de sculpter. Pour écarter ou modifier un geste, travailler sur une copie de study.json et conserver le dossier d'observation intact. Pour démarrer sans courbes manuelles, passer à trace une copie de l'étude de départ contenant `"strokes": []`. Les autres paramètres d'assemblage et de sculpture restent nécessaires.

## Contrats

**trace PROJECT ASSEMBLY STUDY NEW_DIR** lit un projet tsdf.v1 et son assemblage components.v1 ou refine.v1. Le manifeste de l'assemblage doit désigner ce parent et la vue de départ doit appartenir à ce projet. Le format STUDY est celui de sculpt.v1, limité à 256 Kio en CLI, avec un maximum de 96 gestes au total. L'identité de la vidéo, le sujet et le support body sont vérifiés. Les autres paramètres et limites sont ceux de [sculpt](sculpt.md). Aucune vidéo, aucun poids neuronal et aucune connexion réseau ne sont nécessaires une fois ces entrées présentes.

La recherche écrit un dossier neuf par renommage atomique. Ctrl+C annule aux points de contrôle. Les dossiers d'entrée restent intacts. Revenir aux études antérieures ou supprimer uniquement la nouvelle variante pour annuler. En cas d'empreinte incohérente, d'entrée manquante, de vue inconnue, de taille incompatible, de budget dépassé ou de destination existante, la CLI retourne une erreur JSON. Une détection vide est valide. Avec moins de deux autres vues utilisables, les observations restent consultables et aucun nouveau geste n'est proposé.

| Fichier | Contenu |
|---|---|
| trace.json | Schéma 1, opération trace.v1 dans summary, références et empreintes des parents, vues d'entrée, étude initiale et empreintes des trois fichiers suivants |
| features.json | Tableau des lignes retenues par le détecteur, y compris les observations écartées lors de la sélection pour la sculpture |
| study.json | Étude initiale complétée par les gestes proposés. Les réglages de volume, de lissage et d'assise sont conservés |
| preview.png | Tracés superposés à la référence. Vert pour les propositions, ambre pour les autres lignes claires, bleu pour les lignes sombres |

**feature TRACES ID** et `vre::components::volume::feature` consultent le dossier de recherche sans l'altérer. L'identifiant exact, par exemple `ridge-0227`, provient de features.json. La requête vérifie le schéma, les trois empreintes, la taille du manifeste et celle des fichiers, puis renvoie asset, frame, assembly_sha256 et feature. Le manifeste est limité à 2 Mo et chaque sortie à 20 Mo en lecture. Un identifiant absent ou invalide entraîne une erreur. La requête fonctionne hors ligne avec le seul dossier de recherche. Elle ne relit pas les parents.

## Du contraste à la proposition

1. **Détection.** Sur la vue de référence, écarter le fond et les pixels dont la profondeur frontale a été complétée. Filtrer la luminance à trois échelles et utiliser la direction principale de la matrice des dérivées secondes pour estimer le centre à une fraction de pixel. À 2,4, 4 ou 6 pixels de part et d'autre, les deux flancs doivent appartenir à la pièce et différer du centre dans le même sens. Un simple saut de couleur ne suffit pas.
2. **Tracé.** Relier des points de même polarité et de même pièce avec des directions cohérentes. Les segments mesurent au moins 16 pixels et gardent 5 à 128 points. Le moteur examine au plus 100 000 amorces, forme au plus 1 600 lignes et évalue au plus 384 candidats par sujet, classés selon leur contraste et leur longueur. Un motif peut être réparti sur plusieurs lignes.
3. **Vues obliques.** Pour chaque candidat, reprojeter le trajet 3D estimé dans les vues d'entrée dont le cosinus avec la direction de référence est compris entre 0,55 inclus et 0,985 exclu. Écarter les directions très proches d'une vue déjà utilisée. Chercher une seule translation par tracé et par vue dans une fenêtre de ±6 pixels en X et ±2 en Y. Les points pairs choisissent le décalage. Les points impairs vérifient la polarité. La profondeur projetée doit être à moins de 0,03 hauteur de cadre de la surface parente. Une vue retenue exige un score de recherche d'au moins 5, un contraste de contrôle moyen d'au moins 8 sur les points observés et au moins la moitié des points de contrôle avec un contraste d'au moins 8, dont au minimum trois points.
4. **Profondeur.** Comparer la profondeur du centre à la moyenne des deux flancs sur la carte de l'assemblage. Ignorer les écarts dépassant 4 pixels de référence en valeur absolue. Au moins deux tiers des points doivent être exploitables et la moitié des points exploitables doivent présenter une saillie d'au moins 0,05 pixel, avec une médiane d'au moins 0,05 pixel. La médiane utilisée est la valeur centrale supérieure.
5. **Symétries.** Comparer les lignes après réflexion autour de la verticale centrale de la caméra ou rotation de 180° autour de son centre projeté. Les candidates ont la même polarité, des longueurs voisines et des centres proches après transformation. Plus de 60 % des points doivent avoir un voisin à 5 pixels ou moins dans les deux sens. La meilleure correspondance de chaque type est signalée. Une ligne peut avoir plusieurs voisines semblables.
6. **Sélection.** Seules les lignes claires appuyées par deux vues obliques ou plus et par la carte de profondeur peuvent devenir des gestes. Passer par ordre de score décroissant, en contrôlant le trajet interpolé dans sa pièce et les distances aux guides existants. La hauteur proposée vaut 18 % du rayon, plafonnée à 0,85 pixel. Le recalage transversal est limité à 0,5 pixel. Le budget partagé est de 90 millions de visites de pixels et de 96 gestes par étude. Le moteur préserve la décision de sculpter dans une commande séparée. Les limites de la surface peuvent réduire le résultat effectif.

### Lire une ligne

Les coordonnées pixels sont exprimées dans l'image de référence décodée, origine au centre du pixel supérieur gauche. Les points xyz correspondent aux mêmes rayons avec la profondeur du pixel le plus proche de l'assemblage, dans le repère direct Y vers le haut et en hauteurs de cadre. Les coordonnées réelles du geste sculpté après recalage sont enregistrées séparément dans curves.json.

| Champ | Sens |
|---|---|
| id, part, polarity | Identifiant déterministe pour ces entrées, pièce source, ligne claire ou sombre |
| length_px, radius_px, contrast | Longueur, rayon moyen et contraste des flancs sur la luminance filtrée |
| views, matched | Par vue, trame, décalage, effectifs testés, observés et alignés, contraste et décision. matched au niveau du tracé compte les vues retenues |
| depth | paired compte les points mesurables, raised les points avec une saillie d'au moins 0,05 pixel et median_px la médiane signée. Si paired vaut zéro, la médiane conventionnelle vaut zéro |
| peers | Identifiants des correspondances géométriques, transformation et couverture |
| score | Indice de classement sur 1. Poids de 35 % pour les vues plafonnées à trois, 30 % pour la proportion de points en saillie sur tout le tracé, 20 % pour le contraste plafonné à 65 et 15 % pour la longueur plafonnée à 75 pixels |
| decision | proposed pour un ajout, dark pour une ligne sombre, weak_views ou weak_depth pour des indices insuffisants, protected pour un trajet déjà couvert ou hors de sa pièce, budget ou id_conflict pour une limite de l'étude |

Le score ne représente pas une probabilité de relief. Les poses, la carte de profondeur et certaines mesures de contraste partagent les mêmes images. Un reflet mobile peut échapper aux contrôles. Une ligne sombre peut être peinte, en creux, à l'ombre ou dans une ouverture. Aucun perçage automatique n'est réalisé.

## Résultats sur les quatre vidéos

| Sujet | Lignes | Admissibles | Ajouts aux guides 0.8 | Propositions si les guides sont retirés |
|---|---:|---:|---:|---:|
| Bastet | 382 | 146 | 41 | 93 |
| Pendentif | 383 | 106 | 13 | 76 |
| Cube | 198 | 8 | 5 | 7 |
| Pavillon | 384 | 31 | 11 | 20 |
| Total | 1 347 | 291 | 70 | 196 |

Retirer les guides reproduit les mêmes observations avant sélection. Les deux expériences conservent les pièces définies dans l'assemblage. Leurs gestes proposés peuvent différer car l'ordre des exclusions change. Dans la variante conservant les 126 guides, 209 lignes ont au moins une correspondance par symétrie, toutes décisions confondues.

Le comparateur recalcule la caméra de chaque rendu à partir des PLY. Il compare delta.png de la version 0.8 et de la variante augmentée, en excluant les codes nuls et saturés. La zone d'un ajout est définie par son étiquette dans guides.png. Pour 69 ajouts sur 70, au moins un pixel de la zone dépasse +0,1 pixel de relief supplémentaire. Le tracé ridge-0079 du pavillon n'atteint pas ce seuil. Ce contrôle mesure la modification effective de la surface visible. Il ne valide pas la justesse artistique ou physique de chaque geste. L'accord moyen des silhouettes sur huit vues passe de 87,7293 % à 87,7289 %. Les 54 paires avec chevauchement mesurable persistent.

Avec NumPy et Pillow incluant WebP, produire le comparateur des quatre études dans Phase7 contenant traces, à partir de Phase6 et d'un dossier de résultats contenant projets et controles.

```sh
python reports/trace_report.py ../Phase1-HQ/projets ../Phase6 ../Phase7 ../Phase7
```

Le HTML est autonome une fois construit. Les tests sont accessibles via `cargo test --release --locked`. Le test ONNX optionnel suit les [instructions d'installation](phase1.md). Voir [ADR 0010](decisions/0010-trace-evidence.md).
