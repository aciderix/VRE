# VRE 0.14 · Raccorder le relief aux pièces

La commande `bind` relie les fragments de [profils et revers](facets.md) aux triangles de la [sculpture](interpret.md). Elle prépare une déformation locale avec les autres pièces de [l'assemblage](fit.md) comme contraintes. La commande `morph` ajoute la cible réglable `VRE-relief` aux pièces retenues. Les originaux et leurs textures restent disponibles. Le système travaille sur les points des courbes et laisse les intervalles non observés ouverts à une interprétation ultérieure.

## Reproduire le pendentif

Depuis le dépôt, avec les archives 0.10, 0.12 et 0.13 extraites respectivement dans Phase8, Phase10 et Phase11, utiliser les commandes suivantes.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
mkdir -p travail/edits travail/models
vre bind ../Phase8/projets/pendentif ../Phase10/projets/pendentif ../Phase11/projets/pendentif binding/pendentif.json travail/edits/pendentif
vre inspect travail/edits/pendentif
vre anchor travail/edits/pendentif s-144-9-17
vre strand ../Phase11/projets/pendentif s-144-9-17
vre morph ../Phase10/projets/pendentif travail/edits/pendentif travail/models/pendentif
vre inspect travail/models/pendentif
```

Importer `travail/models/pendentif/model.glb` dans Blender. Sélectionner la pièce `body` ou `goutte`, puis la clé de forme `VRE-relief` dans les données du maillage. Faire varier son poids entre 0 et 1. Le poids initial vaut 1. Zéro restitue la géométrie de l'assemblage 0.12. L'éclairage des textures intégrées peut masquer un déplacement très fin. Utiliser un affichage uni et examiner le revers de près. Certains lecteurs GLB ignorent les cibles de morphing.

## Contrat d'opération

La bibliothèque expose `vre::components::volume::facets::bind::{Binding, build, anchor, morph}`. Les dossiers VRE locaux doivent être de confiance. La sculpture 0.10, le résultat de `fit.v1` et les études `facets.v1` doivent désigner le même projet et la même sculpture. Le moteur vérifie l'identité, les empreintes des fichiers et l'ordre des pièces. Les [plans fournis](../binding/) ont quatre champs obligatoires, sans valeur implicite. La CLI limite le JSON à 4 Kio et refuse les champs inconnus.

| Champ | Domaine | Exemples fournis |
|---|---|---|
| `asset` | Identifiant du projet, 1 à 64 lettres ASCII, chiffres, tirets et traits de soulignement | `pendentif` |
| `max_move_px` | Amplitude maximale de 0,01 à 1 | 0,6 |
| `max_gap_px` | Écart maximal de 0,1 à 4 pour participer au calcul | 3 |
| `min_gain` | Gain minimal de corrélation de 0 à 0,5, seuil strict | 0,01 |

Les distances en pixels représentent une distance 3D relative multipliée par la hauteur de l'image. Le repère est direct avec Y vertical. Les pixels source partent du coin supérieur gauche. Le moteur borne le travail à 6 millions de triangles, 10 000 fragments et 100 000 échantillons. Chaque pièce dispose de 3 millions d'entrées de grille de contact, 32 millions de visites de cellules et 50 millions de comparaisons de boîtes. Chaque fichier de données JSON est limité à 64 Mo. L'export accepte les assemblages intégrés VRE sans transformation, jusqu'à 350 Mo en entrée et 18 millions de sommets à examiner sur les pièces modifiées.

Les deux opérations longues publient un dossier neuf par renommage et acceptent Ctrl+C aux points de contrôle. Une entrée incompatible, une incohérence de projection, une limite dépassée, un échec de convergence ou une destination existante produit une erreur JSON. Les commandes de lecture ne modifient aucun fichier. Écarter les sorties pour annuler le calcul. Pour produire une autre variante, repartir des mêmes parents avec un autre plan.

## Choix et protections

1. Reprendre le pixel, la profondeur, le triangle candidat et le score de contrôle dans les données 0.13. Vérifier la concordance avec le point 3D et résoudre les trois poids barycentriques du pixel dans le triangle projeté. Ces poids restent fixes pendant la déformation.
2. Exiger une mesure de contrôle sur au moins la moitié du fragment et un gain moyen supérieur au seuil. Deux points au minimum doivent eux-mêmes franchir le seuil sans dépasser l'écart maximal. Chercher entre triangles successifs un chemin local sur le maillage, avec au plus 96 sommets explorés, un saut maximal de 10 px et un détour géométrique de 6 px pour les sommets intermédiaires. Le contrôle reste une approximation de continuité.
3. Projeter le vecteur vers la cible multivue sur la normale de chaque sommet du triangle. Combiner les contributions pondérées et atténuer sur le premier voisinage du maillage. Les tracés de différentes vues influencent les mêmes sommets quand ils se recouvrent. La correspondance sémantique de deux motifs reste inconnue.
4. Immobiliser les triangles proches des autres pièces, ornements retenus compris. Les boîtes sont élargies des deux côtés pour couvrir le déplacement maximal. Réduire les déplacements si les variations des arêtes dépassent 35 % ou si la variation bornée du produit vectoriel dépasse 40 % de sa norme initiale. Ces bornes couvrent la plage de poids de 0 à 1. Une atténuation persistante sur douze passes entraîne le retour de la pièce à sa base.
5. Contrôler toutes les ancres, y compris les points écartés. Bloquer les sommets des triangles dont le déplacement dégrade l'écart et réexaminer la forme locale, dans la limite de seize passes. Ajuster ensuite l'amplitude globale par moindres carrés pour la pièce. Refuser toute régression finale supérieure à 0,001 px. Recalculer les normales et reporter les variations sur chaque copie de sommet aux coutures UV.

## Sorties et provenance

- `edits/<asset>/binding.json` décrit `bind.v1`, schéma 1, les parents, le plan, les empreintes et le bilan. Les décisions possibles sont `few_checks`, `weak_gain`, `few_drivers`, `disconnected`, `held` et `contributing`. Une courbe écartée peut suivre un mouvement produit par ses voisines.
- `anchors.json` conserve tous les identifiants 0.13. `vre anchor` renvoie une courbe et ses échantillons avec pixel, triangle PLY indexé à partir de zéro, poids barycentriques, position estimée, positions avant et après, scores éventuels et écarts. `driver` indique une participation au calcul. L'identifiant dépend du parent et doit être conservé avec ses empreintes.
- `changes.json` contient les sommets PLY à partir de zéro par pièce, leur position originale et les variations de position et de normale. Certains sommets ont uniquement une variation de normale. Pour rejouer `morph`, ce dossier et les fichiers `filigree.json` et `assembled.glb` du résultat 0.12 suffisent.
- `models/<asset>/morph.json` décrit `morph.v1`, schéma 1, ses parents et l'empreinte de `model.glb`. Les données de base du GLB sont conservées et les variations sont stockées dans des accesseurs épars. Sans modification, le fichier original est recopié à l'identique.

## Résultats et limites

| Objet | Fragments contributeurs | Points actifs | Sommets déplacés | Écart quadratique moyen actif en px |
|---|---:|---:|---:|---:|
| Pendentif | 64 / 112 | 322 | 1 878 | 1,427 → 1,052 |
| Bastet | 32 / 72 | 139 | 924 | 1,232 → 0,862 |
| Cube | 18 / 40 | 84 | 460 | 1,273 → 0,913 |
| Pavillon | 0 / 0 | 0 | 0 | Aucune mesure |

Les 545 points actifs passent de 1,356 à 0,986 px. Sur les 1 378 points, l'écart passe de 1,556 à 1,414 px. Au seuil de 0,001 px, 739 s'améliorent, 639 restent stables et aucun ne se dégrade. Ces écarts mesurent la distance aux cibles estimées sur les mêmes vidéos. Ils ne valident ni la profondeur physique ni la nature du motif. Les textures peuvent contenir des reflets, l'identité de la pièce candidate reste une hypothèse et les régions absentes ne sont pas complétées.

## Contrôle et rapport

Pour les quatre jeux de données dans les mêmes arborescences, avec Blender 4.3 et Python avec NumPy et Pillow, exécuter les commandes suivantes.

```sh
blender -b -t 2 --python-exit-code 1 -P reports/check_binding.py -- travail travail/controle.json
python reports/binding_report.py ../Phase1-HQ/projets ../Phase8/projets ../Phase10/projets ../Phase11/projets travail travail/raccords.html
```

Le contrôle Blender compare les positions réellement importées aux modifications attendues. Il teste l'orientation à quatre poids et les intersections des faces déplacées à poids 1 en excluant les triangles voisins partageant une position de sommet. Les défauts préexistants loin des régions modifiées et les collisions entre deux poids peuvent lui échapper. Le rapport WebGL 2 affiche jusqu'à cinq extraits par pièce modifiée. Il permet aussi de rétablir le GLB complet depuis le fichier 0.12 avec vérification SHA-256 locale dans un navigateur compatible Web Crypto.
