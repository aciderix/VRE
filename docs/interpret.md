# VRE 0.10 · Étudier les saillies, les creux et le contraste

L'opération Rust `vre::components::volume::interpret` vérifie les profils de profondeur des lignes trouvées par [trace.v1](trace.md). Elle prépare une [étude de sculpture](sculpt.md) sans modifier les maillages. Un agent peut consulter chaque ligne, retirer des gestes et produire un modèle dans un autre dossier.

## Exécuter un essai

Depuis le dépôt avec les projets de fusion, les assemblages et les résultats 0.9 correspondants, utiliser des dossiers de sortie neufs.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
P=../Phase1-HQ/projets/bastet
A=../Phase3/projets/bastet
vre interpret "$P" "$A" ../Phase7/traces/bastet profils
vre feature profils ridge-0108
vre sculpt "$P" "$A" profils/study.json sculpture
vre inspect sculpture
vre overlap sculpture verification
```

Sans les tracés 0.9, les recréer avec `vre trace "$P" "$A" studies/bastet.json recherche` et substituer recherche au troisième dossier de la commande interpret. Les entrées s'appuient sur les prédictions en cache et ne nécessitent aucune nouvelle inférence.

## Entrées et sorties

**interpret PROJECT ASSEMBLY TRACES NEW_DIR** demande un projet tsdf.v1, son assemblage et un résultat trace.v1 produit à partir de ces deux entrées. L'opération vérifie les identités, les empreintes des parents, les images de suivi, les coordonnées projetées, les identifiants de pièces et les limites de l'étude. Elle accepte au plus 384 lignes de 5 à 128 points dans la vue principale, avec 1 à 10 vues d'entrée avant sélection angulaire. Chaque vue retenue doit contenir neural.png et alignment.json. Une carte dont l'ajustement est déclaré inutilisable ne vote pas. Une erreur d'intégrité, une destination existante, un fichier manquant ou une étude incompatible interrompt l'opération avec une erreur JSON. L'écriture est atomique. Ctrl+C annule aux points de contrôle.

L'aperçu preview.png représente les hypothèses. Le vert indique les saillies, le bleu les creux, le violet les profils plats, l'ambre les contrastes variables, le rouge les désaccords et le gris les indéterminés. Les lignes plus épaisses sont les interventions proposées. Les observations se trouvent dans features.json et la recette modifiable dans study.json. Le manifeste trace.json identifie l'opération interpret.v1 et référence le manifeste trace.v1 par son empreinte. Les empreintes des cartes neuronales obliques attestent les fichiers employés à cette étape. Seules celles de la référence peuvent être comparées aux empreintes enregistrées dans l'assemblage.

**feature DIR ID** accepte les deux versions de rapport. La requête vérifie l'intégrité des sorties et renvoie la ligne demandée avec le sujet, la trame et l'empreinte de l'assemblage. Les identifiants restent ceux de la recherche correspondante. Conserver le dossier intact et modifier une copie de study.json pour personnaliser l'intervention. Reprendre le dossier précédent pour annuler.

| Champ par ligne | Lecture |
|---|---|
| previous_decision | Décision du détecteur 0.9 avant interprétation |
| profiles | Une entrée par angle avec trame, correspondance photométrique matched, nombre de points utilisables samples, médiane signée median_px, écart médian absolu mad_px et vote |
| class | Hypothèse locale ou motif d'abstention |
| suggested_lift_px | Consigne proposée avant les vérifications de voisinage et les protections du maillage |
| decision | proposed si le geste est inclus, protected si la zone est déjà couverte ou sort de la pièce, budget ou id_conflict si l'étude ne peut plus l'accepter, review si les indices sont insuffisants |

### Mesurer un profil

Le repère 3D est direct avec Y vers le haut et une hauteur de cadre comme unité. Les mesures de profil sont exprimées en pixels de référence. Une valeur positive suggère une saillie. Une valeur négative suggère un creux. Les calculs utilisent des prédictions de profondeur relatives par trame. La géométrie de l'assemblage fournit la position du tracé et le suivi photométrique fournit le décalage d'alignement.

1. Reprojeter les points sur les vues de trace.v1. Rejeter les points trop éloignés de la première surface visible, au-delà de 0,03 hauteur de cadre. Projeter la tangente et adapter la largeur transversale au raccourcissement angulaire local.
2. Échantillonner la proximité prédite au centre puis sur chaque côté à un et deux rayons. Soient A et B les différences entre le centre et la moyenne des flancs aux deux distances. Utiliser `(4A − B) / 3` multiplié par le cosinus entre les axes de prise de vue. Cette différence annule un fond quadratique idéal. Rejeter les discontinuités et les résidus bruts de plus de quatre pixels.
3. Exiger au moins cinq points et la moitié du tracé. Un profil de saillie ou de creux demande au moins 60 % des mesures de même signe au-delà de 0,05 pixel, une médiane d'amplitude minimale 0,08 pixel et une dispersion médiane absolue au plus égale à cette amplitude. Une médiane d'amplitude au plus 0,05 avec une dispersion au plus 0,06 donne un profil plat. Les autres votes sont dispersés ou manquants.
4. Pour une proposition géométrique, exiger un profil valide de référence et au moins deux vues obliques alignées de même signe, avec une majorité stricte parmi les vues alignées. Une opposition directe entre une saillie et un creux bloque le geste. Les vues non alignées sont conservées pour examen et exclues des votes de forme.
5. Le profil plat exige aussi deux confirmations, une majorité et aucun vote de forme sur les vues alignées. Un contraste variable demande zéro correspondance et au moins deux vues avec 75 % des points de contrôle observés et un contraste moyen inférieur à 4 sur 255. Un mauvais recalage peut aussi produire ce signal.

Les seuils sont des choix expérimentaux. La médiane donne un indice local de forme, sans calibration métrique. Les profils ne permettent pas d'identifier à coup sûr une peinture, une matière ou un reflet.

### Modifier la géométrie

Les guides de départ sont conservés. Les gestes automatiques de trace.v1 sont réévalués, sans les empiler avec les nouveaux. La priorité va aux lignes comptant le plus de profils concordants. Les conflits spatiaux et les budgets de [trace.v1](trace.md) restent applicables. La consigne vaut la moitié de la médiane des profils concordants, avec un minimum en amplitude de 0,1 pixel et des plafonds de 0,8 en saillie et de 0,45 en creux. Aucun décalage supplémentaire du guide n'est demandé.

Pour une étude écrite à la main, lift_px accepte [0,1 à 4] ou [−0,6 à −0,1] pixels. Le booléen facultatif dark indique un contraste sombre et vaut false par défaut. À la superposition de deux profils, l'amplitude absolue la plus forte l'emporte. Les anciens JSON restent lisibles. Un appelant Rust construisant directement un Stroke doit préciser dark. Utiliser VRE 0.10 ou plus récent pour les nouveaux gestes signés.

Pour un sommet à graver, les quatre rayons de grille voisins doivent rencontrer une face de sortie à au moins 0,5 pixel derrière ce sommet. Le moteur limite la gravure à 20 % de la plus petite épaisseur ainsi estimée. Un rayon invalide annule la gravure du sommet. Cette approximation ne certifie pas l'épaisseur entre deux rayons. Les contrôles d'orientation et de topologie restent actifs. Dans le résumé de sculpture, engraved compte les sommets reculant de plus de 0,05 pixel pendant la passe de relief et cut_limited compte les sommets limités par cette protection.

## Vérification et résultats

Les tests Rust produisent des profils de surface analytiques à cinq angles et croisent cinq hauteurs avec deux polarités de peinture. Ils vérifient aussi un contraste qui disparaît, des mesures contradictoires, des angles insuffisants, les marges d'épaisseur et le déplacement négatif d'une surface exportée. Ces essais injectent les profondeurs connues et isolent l'interprétation. Le test ONNX réel vérifie séparément le fonctionnement de la prédiction et de la fusion.

| Objet | Lignes | Saillies estimées | Creux estimés | Saillies ajoutées | Gravures ajoutées |
|---|---:|---:|---:|---:|---:|
| Bastet | 382 | 18 | 13 | 5 | 4 |
| Pendentif | 383 | 17 | 4 | 1 | 0 |
| Cube | 198 | 3 | 9 | 3 | 2 |
| Pavillon | 384 | 7 | 1 | 2 | 0 |
| Total | 1 347 | 45 | 27 | 11 | 6 |

Les autres classes comprennent 27 contrastes sans relief net, 268 aspects variables, 102 conflits et 878 indéterminés. Les 126 guides initiaux restent présents. Sur les 17 gestes automatiques, 9 reprennent un identifiant proposé en 0.9. Les 17 zones ont un déplacement moyen de signe conforme à la consigne comparativement à 0.8. L'accord moyen de silhouette sur huit vues passe de 87,7293 % à 87,7294 %. Les 54 paires avec chevauchement détecté restent présentes. Le contrôle ne mesure pas l'exactitude physique des ornements.

Pour recréer l'atlas HTML, utiliser NumPy et Pillow avec WebP. Phase6 contient le témoin 0.8. Phase8 contient les dossiers profils, projets et controles par objet. Le dernier argument de chemin désigne le dossier de publication contenant profils.

```sh
python reports/trace_report.py ../Phase1-HQ/projets ../Phase6 ../Phase8 ../Phase8 --profiles
```

Les vignettes intégrées sont compressées pour la consultation. La mesure utilise les PNG originaux. Les deux rendus neutres comparent la base commune 0.8 et la variante 0.10. La variation moyenne compare les cartes delta.png dans la zone affectée au geste, hors codes manquants ou saturés. Voir [ADR 0011](decisions/0011-signed-profiles.md).
