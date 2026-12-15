# ADR 0009 · Correction unilatérale des assises après sculpture

Décision expérimentale pour VRE 0.8.

Le contrôle par trois projections de la version 0.7 révèle des chevauchements malgré une diminution de l'écart de profondeur moyen. Un défaut de contact et un chevauchement de même épaisseur ont le même coût dans la première passe d'ajustement. Pourtant ils demandent des corrections opposées. Une soustraction booléenne intégrale changerait la topologie, les correspondances de texture et potentiellement les contours.

## Décision

Conserver la première passe et ajouter une étape facultative à sculpt.v1, une fois le support et les reliefs terminés. Les inserts disposent d'une relation vérifiée entre chaque sommet arrière et le sommet avant qui le précède. Le moteur utilise cette information avant la réindexation des PLY. Il borne le déplacement vers l'avant à la marge restante, privilégie la réduction des pénétrations et peut renoncer à la correction pour un insert complet. Le domaine reste en Rust. Le rapport externe compare des exports vérifiés et ne pilote aucune modification du maillage.

## Conséquences

L'absence du nouveau champ conserve le calcul précédent et les anciennes études restent lisibles. Les recettes livrées fixent explicitement le plafond. La géométrie du support, les courbes d'intention, les identifiants et les triangles sont conservés. Une correction des points du dos peut aussi modifier la pente des flancs et leur ombrage. Une diminution des pénétrations peut ouvrir un jeu local. Le rapport distingue ce jeu de l'écart absolu et de l'estimation volumique. Le déplacement des pièces libres ou une correction entre deux inserts demanderaient des contraintes distinctes.

Voir [le protocole et les résultats](../seats.md).
