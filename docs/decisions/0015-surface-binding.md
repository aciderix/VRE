# ADR 0015 · Rattachement barycentrique et déformation réglable

Décision expérimentale pour VRE 0.14.

Les fragments de profil et de revers se trouvent dans le même repère que les pièces. Un échantillon indique une profondeur estimée et le triangle candidat sous le pixel. Une union des surfaces ouvertes superposerait des géométries et pourrait obstruer des ajours ou modifier le jeu d'un fil.

## Décision

Conserver la correspondance par triangle et poids barycentriques dans une couche indépendante. Restreindre les contributions aux fragments continus dont la corrélation locale progresse. Déformer uniquement les sommets proches sur la même surface. Protéger les autres pièces et vérifier la forme des triangles pendant toute l'interpolation.

Le premier essai réduisait l'écart global mais éloignait 40 points de leur cible de plus de 0,001 pixel. Un point exclu de l'ajustement pouvait partager un triangle avec un autre guide. Étendre le contrôle final à tous les points, bloquer les sommets en conflit et réexaminer les triangles voisins.

Stocker les variations de position et de normale par pièce. L'export GLB reprend les nœuds, textures, indices et coordonnées UV de l'assemblage 0.12 et ajoute une cible de morphing par pièce modifiée. Le modèle garde sa base à poids zéro.

## Conséquences

Un agent peut retrouver la vidéo et l'hypothèse portant chaque correction, ou réexporter une variante avec une amplitude réduite. Les ancres restent valables sur la topologie du parent identifié par empreinte. Une nouvelle triangulation exigerait un nouveau rattachement.

Un meilleur ajustement au modèle multivue peut aussi reproduire ses biais. Le filtrage ne distingue pas un reflet d'un relief réel. Les contrôles de triangles écartent les inversions locales, sans preuve générale d'absence d'auto-intersection. Le regroupement des motifs provenant d'angles différents et le traitement des zones sans preuve restent ouverts.
