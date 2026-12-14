# 0030 · Check the stability of a face measurement before using it

Accepted for roadmap step 13. Extends [measurement controls](0029-measurement-controls.md).

## Evidence

On the original relic, changing the enamel threshold by one CIE76 unit changed the fitted plane, the number of rays and the position of a predicted gap. Repeating the same deterministic call concealed this sensitivity. The [experiment and replay](../metrology.md#check_face) compare the threshold sweep with a second method that uses image gradients at marked rim locations.

## Decision

- Keep the fast single measurement and add a separate read-only `check_face` operation. It runs the native detector on one verified image at several declared settings. Reuse the same colour fit, rectification and feature selectors as `measure_face` and `compare_face`. Expose the cost and never rerun the model renderer for a reference-only check.
- Give each claim an explicit centre and radial search interval. Missing, ambiguous and failed trials stay in the denominator. Preserve the observed ranges and the reasons for withholding a repeatability claim.
- Test an alternative plane with interleaved rim marks. Withhold each point once from both the initial and the refined conic fit. Score contrast-supported held-out points in source pixels. The operation reads construction views only. Internal cross-validation on one image leaves frozen evaluation views untouched.
- Compare projections of a unit circle to test the combined effect of translation, radius, inclination and direction. Compare positions on a ring with one-to-one cyclic assignments. Reject an unstable plane even if a repeated feature happens to have the same count in every trial.
- Keep this result local to the request. The operation writes neither geometry nor evidence into a project. Always preserve hashes, inputs and diagnostics when reusing the result.

## Limits

Repeatability is conditional on the supplied hints and thresholds. Multiple folds can agree on the wrong physical edge. Repeated positions vary with camera projection and occlusion. The criterion for each quantity is a conservative screening rule for the prototype. These tests are neither calibrated confidence intervals nor a licence to assume a physical size or an unseen detail. Future inventory work should bind each measurement to its evidence before using it for an edit.
