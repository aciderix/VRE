# ADR 0014 · Étudier les profils et le revers avant de modifier les pièces

Décision expérimentale pour VRE 0.13.

Les guides de la vue principale décrivent mal le dos des objets. Dans une rotation synthétique, les motifs peuvent glisser ou se transformer. Sur le profil du cube, deux recherches concordantes ont produit des déplacements que contredisait un autre angle. Appliquer tous ces déplacements directement aux pièces compromettrait aussi les jeux mesurés en 0.12.

## Décision

Conserver la profondeur fusionnée comme point de départ. Estimer dans chaque image voisine une correction locale de projection à cette profondeur. Distinguer ce recalage en pixels du déplacement axial déduit ensuite de deux recherches de correspondances. Un troisième angle peut rejeter un déplacement. Un quatrième permet de comparer l'image avant et après correction et de revenir à la profondeur initiale pour tout le secteur.

Produire des surfaces indépendantes dans le repère du projet et conserver les résultats négatifs dans les cartes. Limiter les courbes aux fragments qui ont une correspondance et un triangle candidat sur la sculpture. Conserver l'association aux pixels, aux images et à la version des pièces.

## Conséquences

Un agent peut revenir à une proposition écartée, examiner son effet estimé et rejouer une sélection de vues. La corrélation mesure une ressemblance locale. Le recalage peut absorber une part de la parallaxe et toutes les vues partagent la reconstruction initiale. Un gain moyen peut masquer des dégradations locales. Un futur raccord devra traiter séparément les incertitudes de profondeur, les changements de pièce et les intervalles sans observation. Les surfaces ouvertes peuvent se chevaucher.
