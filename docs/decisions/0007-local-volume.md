# ADR 0007 · Volumes locaux et rayons à intervalles multiples

Décision expérimentale pour VRE 0.6.

## Problème

Une paire face et dos suffit pour un support plein. Elle relie artificiellement des surfaces lorsque la trajectoire optique passe plusieurs fois de la matière au fond. Les vidéos générées comportent aussi des incohérences temporelles, des contours mobiles et des poses estimées. Une soustraction stricte à partir d'une seule vue risque de détruire une tige ou un ornement.

## Décision

Utiliser une grille cartésienne bornée dans le repère de la caméra de référence, ajustée à une pièce. L'enveloppe provient de l'assemblage existant. Les masques de plusieurs angles peuvent en retirer de la matière. Conserver le relief initial de face jusqu'à la première bande compatible. Stocker les hypothèses de fermeture locale. Extraire un maillage par Surface Nets, séparer les éventails de triangles disjoints et écarter les petites coques et les coques de volume signé négatif. Réintersecter le résultat après lissage pour les requêtes. Préserver les triangles des autres pièces.

La sortie volume.v1 constitue une branche distincte, liée par empreintes. L'ancien contrat components.v1 garde son audit de contacts exacts. La nouvelle géométrie ne garantit plus cet invariant. Un assemblage en couches reste préférable lorsque la priorité est l'assise exacte des inserts.

## Validation et limites

Deux plaques synthétiques donnent quatre intersections lorsque deux vues de profil confirment l'ouverture. Une seule vue ne déclenche aucune ouverture. L'intégration vérifie la lecture sur disque, les identifiants, les erreurs, le refus d'écrasement et la détection de corruption. Le contrôle visuel des quatre études a motivé la protection de la face avant. Deux projections par objet servent à comparer les silhouettes, avec un parent commun ayant déjà utilisé ces vues. Il reste à gérer les contacts contraints, les régions à plusieurs composants entrelacés et les ambiguïtés de calibration. Voir [le contrat](../volume.md).
