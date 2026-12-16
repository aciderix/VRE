# ADR 0012 · Ajours et filigrane dans une couche indépendante

Décision expérimentale pour VRE 0.11.

Le relief sculpté conserve des détails que la silhouette seule ne décrit pas. À l'inverse, une région sombre peut correspondre à un reflet, à une ombre, à une cavité ou au fond. Transformer chaque contraste en perforation détruirait les reliefs existants et confondrait ces hypothèses.

## Décision

Utiliser la connectivité du fond et sa reprojection de part et d'autre de la référence pour proposer des ajours. Conserver les désaccords et les masques par identifiant. Exiger une sélection explicite et un contrôle de forme pour produire une paroi. Conserver les courbes de sculpture comme guides de fils, avec des sections variables et une recherche optionnelle de passages en profondeur.

Enregistrer les ajouts séparément, dans les coordonnées de la sculpture. Conserver les axes, sections, choix de conception et mesures de reprojection avec les solides. L'assemblage 0.10 reste inchangé.

## Conséquences

Un agent peut retirer un fil, changer sa largeur ou revoir l'ordre de tressage sans refaire l'inférence. La sélection des guides, la forme des sections et la profondeur cachée comportent des choix artistiques. Le score de silhouette ne prouve ni la traversée physique ni la précision de la face arrière. L'assemblage final demandera une stratégie de remplacement, de liaison et de contrôle des contacts avec chaque pièce parente.
