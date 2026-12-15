# 0006 · Répétitions guidées et correction locale de profondeur

## Constat

Pour une série de motifs supposés identiques, dessiner chaque contour manuellement produit des différences de forme qui peuvent s’ajouter aux incohérences de la vidéo. Un premier essai de correction par couleur seule a creusé le moyeu du cube en suivant ses reflets et augmenté l’écart de profondeur sur les angles de contrôle.

## Décision pour VRE 0.5

Le moteur Rust accepte un contour de départ, un centre et une famille de symétries. Il vérifie les transformations candidates sur la vue source, puis calcule une recette complète compatible avec components.v1. Les noms et les déplacements de présentation sont appliqués après la détection. La détection et la construction partagent la même opération d’expansion.

Après reconstruction des couches, le moteur évalue neuf profondeurs le long de chaque rayon dans les vues obliques. Les cartes de la surface parente fournissent une contrainte géométrique robuste. Les couleurs, les écarts locaux entre motifs et la régularité interviennent avec des poids limités. Le déplacement est borné et appliqué au contact de l’insert. Le dos reste fixe. L’opération laisse intactes les sorties précédentes et conserve les données avant correction, les déplacements et les références.

Les mesures internes examinent les prédictions avant et après correction. Une opération distincte compare des assemblages matériels partageant le même projet de départ sur des vues absentes des deux étapes d’assemblage.

## Compromis

Cette approche conserve l’édition par pièce et limite le coût mémoire du volume de recherche. Elle suppose une symétrie approximativement plane dans la vue de départ et une surface avant représentable par une seule profondeur. Le contrôle utilise une reconstruction issue de la même vidéo. Son résultat mesure donc une cohérence interne. Une évaluation de précision physique demande une géométrie indépendante connue.
