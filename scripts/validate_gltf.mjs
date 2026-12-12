// Validate GLB files with the Khronos glTF-Validator, an implementation
// independent of VRE. Fails on any error or warning.
//
//   npm install --no-save --prefix DIR gltf-validator@2.0.0-dev.3.10
//   node scripts/validate_gltf.mjs DIR FILE.glb...
import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const [dir, ...files] = process.argv.slice(2);
if (!dir || files.length === 0) {
  console.error("usage: node scripts/validate_gltf.mjs VALIDATOR_DIR FILE.glb...");
  process.exit(2);
}
const validator = createRequire(join(dir, "package.json"))("gltf-validator");
let failed = false;
for (const file of files) {
  const report = await validator.validateBytes(new Uint8Array(readFileSync(file)), { maxIssues: 20 });
  const { numErrors, numWarnings, messages } = report.issues;
  console.log(`${file}: ${numErrors} errors, ${numWarnings} warnings`);
  for (const m of messages.filter((m) => m.severity <= 1)) {
    console.log(`  ${m.code} ${m.pointer ?? ""} ${m.message}`);
  }
  failed ||= numErrors > 0 || numWarnings > 0;
}
process.exit(failed ? 1 : 0);
