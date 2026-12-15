# ADR 0011 · Interprétation du profil de profondeur avant sculpture

Décision expérimentale pour VRE 0.10.

La détection 0.9 suit un contraste dans plusieurs images et propose des saillies à partir de la carte d'un seul assemblage. Les cartes de cet assemblage et les profondeurs TSDF reprojetées dépendent d'une géométrie commune. Les compter comme plusieurs observations indépendantes renforcerait artificiellement une erreur initiale.

## Décision

Conserver la recherche de correspondances et séparer l'interprétation dans une nouvelle opération interpret.v1. Utiliser les prédictions de proximité par image avant fusion, déjà disponibles dans les projets TSDF, avec leurs ajustements affines. Mesurer un profil transversal à deux échelles qui élimine le fond quadratique et conserver la médiane, la dispersion et les désaccords par vue. Demander le même signe sur la référence et au moins deux trames obliques alignées. Une correspondance incertaine peut rester dans le rapport sans geste de sculpture.

Repartir des guides de l'étude de départ pour produire une variante comparable. Une saillie et une gravure utilisent le même profil radial et des déplacements de signes opposés. Le choix du contraste clair ou sombre est indépendant. Pour un creux, vérifier une marge d'épaisseur sur quatre rayons voisins avant la vérification d'orientation des faces. Le moteur ne perfore aucune paroi intentionnellement.

## Conséquences

La vérification des empreintes relie l'étude, le parent, l'assemblage et le rapport aux gestes proposés. Les empreintes des cartes obliques sont enregistrées à leur lecture. Les versions antérieures des projets ne certifient pas leur contenu initial. Un agent garde le rapport avec la variante pour inspecter les observations d'origine.

Les prédictions proviennent d'un même modèle et les ajustements utilisent la même enveloppe. Une erreur commune à plusieurs angles reste possible. L'instabilité du contraste ne suffit pas pour conclure à un reflet. Le filtrage peut manquer des détails authentiques, notamment les lignes larges, les zones masquées et les ornements visibles sous un seul angle. Des essais sur des prédictions obtenues à partir de rendus de référence seront nécessaires pour quantifier cette erreur.

Voir le [protocole](../interpret.md).
