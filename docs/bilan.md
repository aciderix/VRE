# VRE · Bilan technique et artistique

Périmètre de la branche [feature/photogrammetry-sculpt](https://github.com/aciderix/VRE/tree/feature/photogrammetry-sculpt). Le point de départ du bilan est la version [0.8 au commit 9451c87](https://github.com/aciderix/VRE/commit/9451c87). Le [plan général du produit](roadmap.md) décrit aussi des fonctionnalités prévues sur d'autres axes de développement.

## Ce que l'on peut faire aujourd'hui

À partir des vidéos de Bastet, du cube, du pavillon et du pendentif, le moteur produit un assemblage GLB texturé et des surfaces PLY séparées. Il garde des identifiants de pièces et des données d'origine pour permettre à une IA de retrouver un détail, de modifier la recette et de comparer deux variantes. Une personne choisit encore des paramètres de prise de vue, des contours de pièces et des intentions de sculpture.

| Version | Fonction réellement exercée sur la chaîne | Décision ou limite restante |
|---|---|---|
| [0.1](turntable.md) | FFmpeg décode les vues. Rust combine masques, silhouettes et stéréo, extrait un maillage et attribue des images aux faces | Rotation sur fond simple. La caméra orthographique et l'axe vertical sont supposés |
| [0.2](phase1.md) | Estimation du sens et du rythme de rotation, prédiction monoculaire Depth Anything V2 Small par adaptateur ONNX, recalage et fusion des profondeurs | Les exemples utilisent des repères temporels. La profondeur est relative |
| [0.3](hq.md) | Inférence de détail jusqu'à 1 036 × 1 036 sur les vues principales, ajustement de poses et fusion de distances tronquées près de la surface | La topologie de l'enveloppe limite les détails récupérables. Certaines zones dépendent d'une seule vue |
| [0.4](components.md) | Découpe à partir de contours, dos, inserts, attribution des textures, export séparé et vue éclatée | Les contours, la fonction des pièces et une partie des épaisseurs sont définis par recette |
| [0.5](refine.md) | Recherche de copies par rotation ou miroir, correction locale et comparaison multivue | La pièce exemple et le pivot sont fournis. Une correspondance visuelle peut être fortuite |
| [0.6](volume.md) | Reconstruction locale d'un support et mesure de plusieurs intervalles de matière par rayon | Les cavités sont déduites des silhouettes et des vues disponibles. Les faces cachées restent incertaines |
| [0.7](sculpt.md) | Recalage de courbes, sculpture géométrique, lissage local, protection des ouvertures, mesure des contacts et intersections sur trois axes | Les 126 guides et les hauteurs sont des choix artistiques. Le contrôle par échantillonnage peut manquer des défauts fins |
| [0.8](seats.md) | Correction limitée des faces d'appui, avec comparaison par insert et retour à la géométrie précédente en cas de rejet | Le jeu peut augmenter. Les intersections latérales et les pièces sans assise appariée demandent un autre traitement |
| [0.9](trace.md) | Détection de lignes claires et sombres, réexamen sous plusieurs angles, recherche de symétries, export de gestes et consultation par identifiant | Les segments observés ne renseignent pas directement sur la matière ou la hauteur réelle du relief |
| [0.10](interpret.md) | Profils signés par angle, distinction entre saillie, creux et contraste, gravure limitée par l’épaisseur | Une couleur ou un reflet reste une hypothèse. Les prédictions sont corrélées |
| [0.11](filigree.md) | Contrôle des ouvertures par silhouette, création de parois et de fils indépendants à rayon variable, tressage en profondeur | Les 56 nouvelles pièces demandent encore un ajustement aux surfaces de la sculpture |
| [0.12](fit.md) | Ajustement axial sur les triangles, conservation de la projection, sélection des appuis et assemblage texturé | 53 ajouts intégrés, trois parois de Bastet à revoir. Les attaches physiques restent à concevoir |
| [0.13](facets.md) | Reconstruction locale des profils et du revers, comparaison sur un angle réservé, retour du tracé au pixel et au triangle candidat | 7 vues sur 11 acceptées. Les surfaces ouvertes restent distinctes de la sculpture et les 224 fragments restent à raccorder |
| [0.14](binding.md) | Rattachement des échantillons aux triangles, transfert local du relief et déformation GLB réglable par pièce | 114 fragments contribuent à cinq pièces. Les doublons entre angles et la continuité des motifs restent à étudier |

Les commandes et la bibliothèque Rust partagent le même calcul. Les résultats d'une opération longue sont publiés dans un nouveau dossier. Les manifestes enregistrent les entrées, les paramètres et des empreintes. Les rapports Python, les contrôles Blender et les comparateurs HTML servent à l'inspection. L'inférence neuronale requiert son propre adaptateur. Les calculs ont été testés sur CPU.

## Ce qui a été mesuré

Les quatre assemblages 0.8 totalisent 38 pièces, dont 29 inserts. Les maillages PLY ont été contrôlés pour la fermeture, la connexité et le signe du volume. Les modèles GLB ont été relus dans Blender. Le volume commun estimé de chaque paire insert-support diminue par rapport à 0.7. La baisse médiane par paire est de 59,2 %. Les huit scores de silhouette sont inchangés. Sur 188 paires de pièces, 54 présentent encore une intersection détectée. Certaines peuvent correspondre à un emboîtement voulu.

Sur la grille de décision, la pénétration moyenne passe de 0,047 à 0,024 pixel et le jeu moyen de 0,064 à 0,096 pixel. Sur une grille différente, l'écart absolu moyen passe de 0,148 à 0,137 pixel. Les résultats dépendent donc du point d'échantillonnage. Ces écarts concernent l'assemblage calculé. La distance à un objet physique réel demeure inconnue.

Une vidéo générée peut changer de forme, de texture ou d'éclairage pendant la rotation. Le système traite une séquence de vues d'un objet en rotation, avec une étendue angulaire donnée. Il ne couvre pas encore une caméra libre ou un panorama équirectangulaire. Le cube n'offre qu'environ un demi-tour exploitable dans l'étude. Une surface fermée peut toujours comporter des auto-intersections, des déformations ou de mauvaises textures.

## Avancée de la version 0.9

Les 1 347 segments extraits restent identiques quand on retire les guides de sculpture. Avec les 126 guides manuels de la version 0.8, 70 lignes supplémentaires sont sélectionnées et sculptées. Dans un second essai, le moteur a pu recalculer les quatre objets avec 196 gestes automatiques seuls, répartis différemment. Les contours de pièces et les paramètres de rotation restent ceux des études préparées en amont.

La variante avec les guides initiaux contient 5 898 470 triangles. L'accord moyen des silhouettes passe de 87,7293 % à 87,7289 %. Le maillage de 69 des 70 zones ajoutées avance de plus de 0,1 pixel de référence à au moins un endroit. Ce test prouve que le geste a modifié la géométrie visible. Il ne prouve pas qu'une nervure physique existait dans la vidéo. Les 54 paires présentant des chevauchements restent à examiner.

## Avancée de la version 0.10

La variante 0.10 réexamine les mêmes tracés à partir des profondeurs prédites sous plusieurs angles. Elle conserve les 126 guides de départ et ajoute 11 saillies et 6 gravures après contrôle des zones protégées. Les 17 gestes remplacent la sélection automatique de 0.9. La distinction entre peinture et reflet reste à valider sur des rendus de référence passés par le modèle neuronal.

## Trajectoire proposée et critères de passage

| Priorité | Objectif pour l'agent | Preuve recherchée avant de généraliser |
|---|---|---|
| 1. Détails | Étendre la détection aux arêtes simples et distinguer une ligne peinte, une saillie et un reflet | Mesurer les faux reliefs sur des rendus de référence avec et sans peinture, avec et sans déplacement de la lumière |
| 2. Ajours et filigranes | Distinguer une découpe, un creux, une ombre et un trait peint. Restituer les vides confirmés et leurs parois | Exiger des observations cohérentes de fond ou de parallaxe sur des angles distincts. Vérifier la fermeture et la silhouette après une découpe |
| 3. Profils et faces cachées | Rechercher les détails depuis plusieurs vues de départ et relier les mêmes courbes en 3D | Mesurer les désaccords de reprojection par angle, conserver les zones sans preuve et comparer sur des vues réservées |
| 4. Construction et matières | Proposer les limites de pièces, les contacts intentionnels et les matériaux. Améliorer les raccords et séparer éclairage et couleur | Mesurer le jeu, les intersections, le caractère éditable et les raccords de texture, avec une revue artistique distincte |
| 5. Boucle d'agent | Interroger une région, générer des variantes locales, vérifier les conséquences et conserver ou annuler une intervention | Rejouer chaque décision depuis les données initiales avec un budget, une provenance et une mesure par zone |

Pour mesurer la précision géométrique, il faudra également des objets numériques aux dimensions connues, rendus sous plusieurs éclairages avec des vues réservées. Les quatre vidéos servent à évaluer l'utilité artistique du système. Elles ne donnent pas de vérité terrain pour les formes invisibles.
