# 0032 · Draw from registered reference images before building an asset

Accepted for roadmap step 14. Extends [native multi-view tools](0015-native-multiview.md) and [relative depth](0026-relative-depth.md).

The Guardian study exposed a gap between identifying a feature in the images and building it. A model can improve its outline score while the artist still chooses the shape of the eyes and jewellery by eye. A visual hull cannot separate an inlay from its support.

Use the reference workspace as the starting point for drawing. An agent identifies a part, aligns the views and names corresponding stations along it. VRE measures image evidence at those stations and solves for geometry before any project exists. Preserve missing depth, surface conflicts and local measurements. Keep construction and subsequent checks separate. Initial support covers registered parallel views and explicit correspondences. Generated viewpoints are hypotheses.

The read-only [blueprint](../blueprint.md) operation proposes a VCL document. Creating a project is a separate action. The existing document schema and camera conventions stay in place. Local relative depth can accompany a trace. Using its values to set distances would need a separate calibration and test. The tool catalog stays within the existing budget by referring analysis tools to the shared camera schema and reducing repeated detail enums.
