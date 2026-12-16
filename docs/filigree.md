# VRE 0.11 · Ajours et filigranes

`filigree.v1` étudie les ouvertures visibles sur une vidéo de rotation et crée des pièces indépendantes à partir des courbes suivies par [sculpt](sculpt.md). Le calcul Rust est accessible par `vre::components::volume::{filigree, Filigree, Wire, Rim, detail}`. Les sorties constituent une étude de forme à échelle relative. Aucune opération booléenne n'est appliquée à la sculpture.

## Essai sur le pendentif

Depuis le dépôt, utiliser le projet TSDF de [0.3](hq.md) et la sculpture de [0.10](interpret.md) correspondante. Le dossier parent de chaque destination doit exister. Aucune nouvelle inférence n'est requise.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
P=../Phase1-HQ/projets/pendentif
S=../Phase8/projets/pendentif
mkdir -p essais
vre filigree "$P" "$S" filigree/pendentif.json essais/pendentif
vre inspect essais/pendentif
vre detail essais/pendentif gap-956-71
vre detail essais/pendentif rim-gap-956-71
vre detail essais/pendentif wire-volute-0-0
```

Le dossier `projets` de 0.10 est dans son archive complète. Si besoin, recréer la sculpture avec `vre sculpt "$P" ../Phase3/projets/pendentif ../Phase8/profils/pendentif/study.json "$S"`. Les quatre [plans fournis](../filigree/) sont liés aux vidéos par empreinte.

## Contrat de création

`vre filigree PROJECT SCULPT PLAN NEW_DIR` demande une sculpture vérifiable, le projet source correspondant et un objet JSON strict de 64 Kio au plus en CLI. Le programme contrôle l'identité du projet, les caméras, les empreintes des masques, du maillage et des courbes. Les empreintes de la couleur et de la profondeur de référence sont enregistrées lors de l'opération. Les entrées locales doivent être de confiance.

| Champ | Sens et bornes |
|---|---|
| `asset`, `source_sha256` | Nom de l'actif et empreinte de sa vidéo |
| `wires` | De 0 à 64 guides distincts, dans l'ordre de construction |
| `guide`, `closed` | Identifiant du tracé dans curves.json et booléen de fermeture. Les extrémités d'une boucle doivent être à 3 px ou moins |
| `radius_px`, `lift_px` | Rayon de base de 0,5 à 6 px et décalage selon l'axe vers la caméra de −8 à +12 px |
| `weave` | Option booléenne, désactivée par défaut. Autorise le déplacement local en profondeur des fils ouverts |
| `rims` | De 0 à 8 ouvertures distinctes. Chaque entrée indique `opening`, `width_px` de 2 à 32 et `thickness_px` de 1 à 32 |

Tous les champs sauf `weave` sont obligatoires. Les identifiants utilisent lettres ASCII, chiffres, tiret et soulignement. Longueurs maximales de 64 caractères pour l'actif, 59 pour un guide et 60 pour une ouverture. Pour une première analyse, fournir les deux listes vides. Le rapport et la carte sont alors produits sans GLB ni PLY. Reprendre les identifiants du rapport pour une autre opération dans un dossier neuf.

La limite est d'un million de triangles par couche. Les guides comportent 4 à 4 096 points, une longueur projetée de 5 à 3 072 px et des intervalles de 6 px maximum. Une entrée incompatible, une paroi refusée, un guide discontinu, un pincement extrême ou un maillage dégénéré invalide toute la proposition. Les erreurs CLI sont en JSON. Ctrl+C annule aux points de contrôle. Publication par renommage après validation. Pour annuler, écarter le nouveau dossier. Les parents restent intacts.

## Origine des décisions

**Ajours.** Le fond est connecté sur huit voisins. Les zones de moins de 32 pixels et celles qui rejoignent le bord sont écartées. Au plus 512 candidats sont admis. La profondeur médiane de la bordure exige huit pixels valides. Une absence de profondeur produit `missing_depth`. Le moteur reprojette jusqu'à 2 048 échantillons de chaque région dans les autres vues de 8 à 55 degrés. Pour chaque point, le centre et les deux positions à ±3 px de profondeur doivent toucher la même composante de fond entourée. Le score est la fraction de points dans la composante dominante. Une vue de chaque côté doit atteindre 60 % pour obtenir `supported_opening`. Les autres candidats restent `unconfirmed`. Les scores dépendent des masques et du calibrage. Un contraste sur la matière ne suffit jamais à lui seul. Les ombres et les cavités opaques peuvent rester indiscernables.

**Parois.** Un contour radial de 192 directions part du centre de la région. La largeur est plafonnée par le plan et par le fond suivant. La section arrondie comporte 16 sommets. La proposition exige au moins 1,5 px de matière par direction, un recouvrement du vide de face (intersection sur union) d'au moins 94 % et au plus 5 % de la bande projetée sur du fond. Ces contrôles utilisent le profil lissé avant triangulation. La paroi interne et le revers sont dessinés. La méthode peut refuser des formes concaves ou complexes.

**Fils.** Les guides sont rééchantillonnés selon la longueur projetée, par pas de 1,25 px au maximum. Lissage distinct du tracé, de la profondeur et du rayon. Le contraste de part et d'autre du tracé module le rayon qui est ensuite limité dans les virages. Les tubes ont 16 sommets par section et leurs extrémités sont fermées. Le tressage optionnel examine 49 décalages de −12 à +12 px et privilégie un trajet régulier sans chevauchement avec les fils déjà traités. Les boucles gardent leur axe. Ce calcul approché sur les axes ne garantit aucune distance minimale entre surfaces. Les parois et le parent sont exclus de ce calcul.

## Inspection et provenance

Les positions sont exprimées en coordonnées droitières, Y vertical, une unité par hauteur de l'image de référence. Les pixels ont leur origine en haut à gauche, avec Y vers le bas. La profondeur relative vaut 1,5 moins la projection du point sur l'axe vers la caméra. Aucune conversion physique n'est connue.

- `filigree.json` conserve le plan, les parents, les caméras, les empreintes et le résumé. `vre inspect LAYER` vérifie les sorties et retourne le résumé, dont les identifiants des ouvertures et des pièces.
- `vre detail LAYER ID` vérifie la couche et renvoie l'actif, la référence et une entrée de `details.json`. Les deux commandes sont en lecture seule. Toute empreinte de sortie invalide ou tout identifiant absent produit une erreur.
- `gap-X-Y` identifie le premier pixel de la zone en ordre ligne puis colonne pour ce masque. Le détail contient les segments horizontaux [x, y, longueur], la profondeur de bordure et les résultats par vue. Un autre masque peut changer cet identifiant.
- `wire-GUIDE` expose les positions, rayons et corrections de tressage par échantillon. `rim-gap-X-Y` expose le centre et les rayons intérieur et extérieur par angle depuis +X dans le sens horaire. Les indices de nœuds suivent l'ordre du plan.
- `preview.png` colore les ouvertures étayées en vert et les incertaines en orange. `model.glb` contient uniquement les ajouts avec un laiton de présentation. Chaque solide est aussi disponible dans `parts/ID.ply`.

## Contrôle externe et résultats

Pour un dossier d'essais organisé par actif, Blender 4.3 contrôle les triangles, la fermeture, l'orientation, la caractéristique d'Euler, les auto-intersections hors sommets partagés et les paires de surfaces qui se coupent. Le dernier argument est le dossier facultatif des sculptures. Le rapport ne mesure ni volume de pénétration ni inclusion totale. Le générateur Python avec Pillow crée une page autonome pour navigateur WebGL 2.

```sh
blender -b --python-exit-code 1 -P reports/check_filigree.py -- essais controle.json ../Phase8/projets
python reports/filigree_report.py ../Phase1-HQ/projets essais filigree.html controle.json
```

| Actif | Candidats | Ajours étayés | Fils | Parois | Triangles | Paires en intersection avec 0.10 |
|---|---:|---:|---:|---:|---:|---:|
| Pendentif | 7 | 2 | 44 | 2 | 289 600 | 71 |
| Bastet | 21 | 3 | 2 | 3 | 25 248 | 5 |
| Pavillon | 18 | 0 | 2 | 0 | 5 408 | 2 |
| Cube | 0 | 0 | 3 | 0 | 17 184 | 3 |

Sur le pendentif, désactiver `weave` avec le même plan donne 71 paires en intersection **entre ajouts**. Avec le tressage, aucune intersection de ce type n'a été détectée dans les quatre couches. Le contrôle distinct **avec les sculptures 0.10** relève 81 paires, dont 71 sur le pendentif. Chaque nouvelle pièce recoupe au moins une pièce du parent. L'étape suivante est d'identifier les surfaces à remplacer et les appuis intentionnels avant un assemblage. Les 56 solides indépendants ne constituent pas une pièce prête à fabriquer.
