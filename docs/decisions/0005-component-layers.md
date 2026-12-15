# 0005 · Reconstruire des pièces guidées par une vue

## Constat

Les sélections du premier maillage partagent des arêtes. Isoler une sélection expose souvent une ouverture. Sur une vidéo générée, les images disponibles ne décrivent ni le fond d’un logement ni les assemblages mécaniques.

## Décision pour VRE 0.4

Construire un dérivé indépendant du projet tsdf.v1. Un agent indique une vue, des contours, les retraits éventuels et les déplacements de présentation. Le noyau Rust ajuste les contours selon les couleurs. Il transfère les étiquettes vers des vues voisines sous contrôle de profondeur et de couleur. Un adaptateur facultatif calcule les prédictions de détail par recadrage.

Chaque rayon de la vue principale porte un intervalle de matière qui peut être partagé entre un insert et son support. La même triangulation définit le dessous de l’insert et son logement avec des orientations opposées. Les faces PLY gardent leur rôle et leur éventuelle source de couleur. L’export GLB regroupe les pièces dans des nœuds nommés. Le modèle éclaté change uniquement leurs translations. Le format assembly.json est indépendant de project.json, qui reste intact.

## Conséquences

Les découpes traversantes suivent une direction commune. Un rayon ne peut décrire deux intervalles séparés par un vide. Cette représentation convient surtout aux médaillons, façades et ornements. Les branches, les volumes emboîtés, les profils et les dos très différents du devant restent difficiles. La capture par révolution et le modèle multivue parent restent disponibles séparément. La fermeture topologique ne démontre ni l’exactitude des contacts ni la fabricabilité.
