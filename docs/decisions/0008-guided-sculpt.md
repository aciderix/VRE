# ADR 0008 · Sculpture guidée sur une branche volumétrique

Décision expérimentale pour VRE 0.7.

Les filigranes brillants et les détails de faible largeur donnent des profondeurs monoculaires irrégulières. Sur une vidéo synthétique, les reflets peuvent changer de place et les objets eux-mêmes peuvent varier entre les vues. Conserver un tracé d'intention modifiable permet de chercher une crête voisine dans l'image et de séparer la décision artistique des observations.

## Choix

Rejouer volume.v1 sur les cartes et assemblages existants. Appliquer sculpt.v1 avant l'export et réintersecter la surface finale. La branche possède son propre historique et ses empreintes. Les contrôles de volume.v1 restent disponibles. La requête point distingue le support volumétrique et la modification visible de la scène.

Le geste est une courbe dans le repère des pixels de référence. Une interpolation de Catmull-Rom, un recalage transversal borné, un profil de relief et une subdivision conforme en font une modification géométrique. La première expérimentation faisait varier la hauteur à chaque échantillon de contraste. Cela produisait des irrégularités sur les ors du pendentif. La hauteur dépend maintenant du contraste moyen du tracé et le décalage du centre est filtré le long de la courbe.

Le moteur ajuste séparément la profondeur des faces de contact des inserts. Une partie de leur épaisseur est réservée. Les surfaces sont réévaluées sur une troisième grille après les modifications. La résolution des contacts est limitée par la vue frontale, les défauts de la surface volumétrique et la borne de déplacement.

## Conséquences

Les propriétés utiles à une IA comprennent la recette, les points recalés, le contraste de l'image, les déplacements visibles et les mesures de contact. L'ajout d'une courbe ne garantit pas que toute sa longueur puisse être sculptée. Des zones masquées, trop abruptes ou verrouillées peuvent interrompre le motif. La position des contrôles et les paramètres de profil restent des choix artistiques. Ce premier modèle de geste ne garantit pas le suivi des courbes autour du dos d'un objet. Voir [le contrat](../sculpt.md).

## Contrôle après export

L'écart moyen mesuré sur l'assise ne décrit pas les contacts latéraux. Une seconde opération indépendante relit les PLY de la branche et estime leur intersection par paires dans trois directions orthogonales. Les intervalles conservent les cavités. Les coordonnées des témoins, le support par axe et l'empreinte du manifeste permettent à l'agent de revenir à chaque zone. Une soustraction automatique risquerait de détruire une intention d'assemblage ou un ornement fin. La décision de retouche reste séparée du diagnostic. Le coût de cette simplicité est la sensibilité à l'échantillonnage et à la qualité des solides exportés.
