# ADR 0013 · Ajustement du filigrane le long des rayons de référence

Décision expérimentale pour VRE 0.12.

Les 56 pièces indépendantes de la version 0.11 recoupent les sculptures 0.10 sur 81 paires. Une translation rigide calculée au pire point de chaque pièce risquerait de décoller tout un fil pour franchir un seul relief. Une vérification sur une carte discrète de profondeur pourrait manquer un croisement étroit.

## Décision

Comparer les triangles des exports PLY dans le plan de la caméra orthographique. Rassembler les contraintes par section et conserver le même déplacement axial pour chacun des seize sommets de cette section. Borner la différence entre sections consécutives et conserver l'ordre de passage des fils. Contrôler à nouveau les surfaces après application. Conserver la courbe modifiée et la translation par section dans une couche distincte.

L'assemblage garde les nœuds, textures et pièces de la sculpture. Ajouter seulement les candidats disposant de zones d'appui proches et d'un jeu suffisamment faible sur la longueur. Garder les autres dans le GLB de révision avec leurs diagnostics. Les paramètres et le seuil du 90e centile sont des choix de conception.

## Conséquences

Un agent peut vérifier les déplacements, sélectionner une paire de points et rejouer le calcul avec un autre budget. Le contrôle porte sur l'axe de la vue principale. Les pièces peuvent rester séparées ou sembler décollées sur le côté. Les appuis proposés ne sont pas des fixations physiques. Une future opération de liaison devra définir les contacts intentionnels, leurs dimensions et leurs contraintes de fabrication.
