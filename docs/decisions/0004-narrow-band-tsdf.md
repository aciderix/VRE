# 0004 · Fusion projective dans une bande autour de la surface

Décision retenue pour le mode expérimental de VRE 0.3.

## Problème

Un motif en relief peut rester lisible dans une seule vue. Le vote strict de la fusion 0.2 efface souvent ces motifs. Les vidéos générées présentent aussi des dérives locales et des reflets qui peuvent donner une impression de relief. Une grille dense à la résolution de l’image pèserait lourd sur CPU.

## Choix

Conserver le chemin de fusion strict. Ajouter une opération distincte qui échantillonne des distances signées tronquées le long des normales lissées du maillage subdivisé. Le calcul se fait à la demande dans une bande d’épaisseur bornée. Le moteur Rust ajuste les paramètres de profondeur et de caméra par vue, favorise les vues proches de la normale, tempère les déplacements qui détériorent les silhouettes et contrôle l’orientation des triangles. Il conserve l’identité de la source dominante, les votes, les conflits et le déplacement effectivement appliqué.

Le lot depth.v2 contient les cartes de depth.v1 et des prédictions complémentaires ciblées. Les lots v1 et les projets antérieurs restent lisibles. Un nouveau lot est créé à chaque enrichissement. Les poids et le moteur ONNX restent externes.

## Conséquences

La connectivité est héritée de l’enveloppe. Cette fusion ne peut donc pas ouvrir une dentelle obstruée ni séparer des pièces soudées. Une grille de distance volumétrique généraliste et une optimisation globale de toutes les poses restent des pistes distinctes. Les prédictions réservées permettent de surveiller la cohérence interne. Il faut aussi vérifier le contour, les vues obliques et la dépendance à une seule image.
