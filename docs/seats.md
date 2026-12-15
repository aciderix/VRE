# VRE 0.8 · Réduire les chevauchements sous les inserts

Une IA peut activer ce réglage pour un assemblage possédant des inserts et un support principal nommé `body`. Le moteur agit sur le dos de chaque insert après la sculpture. Les coordonnées restent relatives à la hauteur du cadre de référence. Une correction de 1 px en profondeur vaut une hauteur de cadre divisée par la hauteur de l'image en pixels.

## Reproduire et comparer

Les études de ce dépôt incluent le champ facultatif `seat_px` de [sculpt.v1](sculpt.md). Un nombre strictement positif inférieur ou égal à 2 et à `fit_px` active la correction. Les exemples utilisent 1,5. L'absence du champ ou la valeur JSON null désactive cette étape. Pour obtenir un témoin avec le même moteur, omettre ce champ dans une copie de l'étude. L'opération conserve les empreintes des parents et l'étude dans l'historique du nouveau volume.

Exemple à partir des projets de profondeur et des assemblages parents déjà produits, depuis la racine du dépôt.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
mkdir -p ../Phase6/projets ../Phase6/controles
vre sculpt ../Phase1-HQ/projets/cube ../Phase3/projets/cube studies/cube.json ../Phase6/projets/cube
vre overlap ../Phase6/projets/cube ../Phase6/controles/cube
vre piece ../Phase6/controles/cube arc-droit
vre inspect ../Phase6/projets/cube
```

Utiliser des destinations neuves. Chaque opération de calcul écrit un dossier distinct et atomique. Une interruption ou un échec empêche la publication de la sortie concernée. Revenir au dossier témoin pour annuler. Les commandes de lecture et les aperçus ne modifient aucun modèle. Les projets parents sont nécessaires pour recalculer la sculpture. Les fichiers exportés suffisent pour recalculer les intersections. Les vues front, right et top de [overlap.v1](sculpt.md) localisent les chevauchements résiduels.

## Méthode et diagnostics

1. Repérer les triangles de dos des inserts par leur rôle dans l'assemblage. Vérifier la parité des indices des faces avant et arrière. Le moteur conserve la correspondance avec les sommets avant l'éventuelle subdivision des reliefs.
2. Comparer les profondeurs des faces d'appui avec la première surface du support final sur quatre grilles décalées. Pour chaque échantillon, une valeur positive indique que le dos dépasse la surface du support. Une valeur négative indique un jeu. Cette approximation est moins fiable dans les cavités ou près d'un changement brusque de profondeur.
3. Calculer dix itérations de correction projetée. Les poids barycentriques répartissent la correction entre les trois sommets. Le poids résiduel d'un jeu est de 0,14 contre 1 pour une pénétration. Les corrections vont uniquement vers la caméra. Le moteur respecte la limite additionnelle seat_px, la limite nette fit_px et réserve au moins 48 % de l'épaisseur initiale projetée sur le rayon du sommet correspondant.
4. Essayer par insert des multiplicateurs décroissants de 1 à 0,125 sur une grille décalée de (+0,13, −0,07) pixel. Exiger au moins 16 observations, une pénétration moyenne initiale supérieure à 0,00001 px et une diminution supérieure à 0,000001 px. L'augmentation admissible de l'écart absolu moyen est le minimum entre 15 % de sa valeur initiale et 0,02 px. Vérifier l'orientation et l'aire des triangles. Recontrôler les positions effectivement retenues et restaurer l'insert si le contrôle échoue. La surface du support ne change pas.
5. Mesurer l'écart absolu final sur une autre grille décalée de (−0,31, +0,17) pixel. Évaluer les volumes exportés via overlap. Les deux contrôles utilisent les mêmes maillages avec des échantillonnages différents.

Une étude hors limites, des indices d'insert incohérents, une topologie invalide ou plus de six millions d'échantillons appariés sur les cinq grilles de correction provoquent une erreur JSON. Une assise insuffisamment observée conserve sa géométrie. Les pièces libres et les chevauchements latéraux entre inserts ne sont pas directement traités.

| Entrée de summary.art.contact.parts par identifiant | Lecture |
|---|---|
| seat.applied, gain | Décision pour l'insert et multiplicateur retenu |
| seat.vertices, max_px | Nombre de sommets ayant avancé et déplacement maximal en pixels |
| seat.missing | Échantillons sans surface de support sur la grille de décision |
| seat.before, seat.after | Mesures sur cette grille immédiatement avant et après correction |
| paired, penetration_px, gap_px, absolute_px | Nombre d'observations communes, moyennes des parties positive et négative en valeur absolue, somme des deux moyennes. Chacune utilise le total des observations appariées |
| final_check | Contrôle indépendant entre l'assemblage d'origine et la sculpture finale. Comparer after_px entre les deux exécutions pour isoler l'effet du réglage |

## Étude sur les quatre assemblages

Le générateur facultatif utilise Python, Pillow et DejaVu Sans. Il vérifie les empreintes de rattachement des rapports aux projets, les paramètres de grille, les parents, les études, la liste des nœuds, le support et les guides. Les deux dossiers doivent contenir les quatre sous-dossiers de projets et de contrôles produits avec les mêmes entrées.

```sh
python reports/seat_report.py ../Phase5 ../Phase6
python reports/overlap_report.py ../Phase6/controles 0.8
```

| Objet | Inserts | Baisse de la somme des volumes communs insert-support | Écart absolu final 0.7 → 0.8 |
|---|---:|---:|---:|
| Bastet | 5 | 50,5 % | 0,078 → 0,074 px |
| Cube | 11 | 50,4 % | 0,124 → 0,114 px |
| Pavillon | 2 | 36,8 % | 0,279 → 0,265 px |
| Pendentif | 11 | 48,9 % | 0,152 → 0,138 px |

Les 29 paires insert-support présentent une diminution du volume commun estimé, avec une baisse médiane de 59,2 %. La somme par objet additionne les estimations de chaque paire. Les objets ont des échelles différentes. Les 54 paires initialement signalées sur 188 conservent une intersection détectable. Les 8 scores de silhouette sont inchangés.

Sur 281 080 observations de la grille de décision, la pénétration moyenne passe de 0,047 à 0,024 px et le jeu de 0,064 à 0,096 px. L'écart absolu moyen y augmente de 0,110 à 0,120 px. Sur les 281 165 observations de la grille indépendante, l'écart absolu moyen diminue de 0,148 à 0,137 px. Cette différence montre la sensibilité aux positions des rayons. Les chiffres décrivent les maillages et ne fournissent aucune tolérance de fabrication. Voir [ADR 0009](decisions/0009-insert-penetration.md).
