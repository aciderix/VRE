# ADR 0010 · Découverte de tracés avant sculpture

Décision expérimentale pour VRE 0.9.

## Problème

En 0.8, un guide décrit déjà le trajet d'un ornement. Son recalage transversal peut suivre un bord lumineux mais ne peut pas découvrir une ligne absente de la recette. Dans les vidéos de synthèse, la peinture, le métal poli, un reflet mobile et un relief réel peuvent tous produire une ligne lumineuse. Deux textures voisines peuvent aussi se ressembler par hasard.

## Décision

Faire de la recherche une opération Rust autonome, avec un aperçu et une sortie compatible avec le contrat sculpt.v1. Chercher des lignes à deux flancs par dérivées secondes à plusieurs échelles dans la vue principale. Conserver les lignes sombres à des fins d'inspection. Mesurer séparément la cohérence lumineuse après reprojection et la saillie dans la profondeur estimée. Les symétries suggèrent des correspondances à l'agent et n'ajoutent aucune géométrie à elles seules.

Les guides d'origine interviennent lors de la sélection pour éviter la superposition avec les gestes existants. Une recette sans tracés peut donc donner les mêmes observations. L'assemblage 0.5 fournit toujours les limites des pièces et des hypothèses de profondeur. L'opération ne dépend ni d'un nouveau modèle neuronal ni de l'éditeur de bureau.

## Conséquences

Un agent peut examiner les indices, changer les hauteurs, refuser les propositions ou comparer une variante avec une sculpture antérieure. Il doit conserver le rapport de détection avec l'étude modifiée pour garder les raisons de chaque choix. Le manifeste sculpt.v1 conserve le geste appliqué. Les identifiants de détection sont locaux à une exécution et doivent être associés à leur manifeste.

Le résultat dépend des poses, des profondeurs et des limites de pièces déjà estimées. Les angles n'apportent pas d'indépendance statistique par rapport à la surface parente. L'algorithme privilégie les bandes claires étroites. Une arête unilatérale, une incision et un trou demandent des tests géométriques distincts. La formule de hauteur demeure un réglage artistique.

Voir [le contrat et les mesures](../trace.md).
