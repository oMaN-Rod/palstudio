// Merge independently baked rosters (for example, monsters and tower leaders).
// Validate all GLBs and manifest references before copying any of them.
import { readFileSync, writeFileSync, copyFileSync, statSync } from "node:fs";
import { join, basename } from "node:path";
import { execFileSync } from "node:child_process";

if (process.argv.length < 3)
  throw Error("Pass one or more parser output directories");
const destination = "frontend/static/models/pals";
const manifestPath = "data/json/pal_meshes.json";
const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
const incoming = new Map();
for (const output of process.argv.slice(2)) {
  const dir = join(output, "models/pals_web");
  execFileSync(process.execPath, ["scripts/verify-game-models.mjs", dir], {
    stdio: "inherit",
  });
  const entries = JSON.parse(
    readFileSync(join(output, "pal_meshes.json"), "utf8"),
  );
  for (const [id, entry] of Object.entries(entries)) {
    if (basename(entry.file) !== entry.file || !entry.file.endsWith(".glb"))
      throw Error(entry.file);
    const file = join(dir, entry.file);
    if (
      incoming.has(id) ||
      statSync(file).size !== entry.bytes ||
      entry.triangles < 1
    )
      throw Error("Bad model manifest for " + id);
    incoming.set(id, file);
    manifest[id] = entry;
  }
}
for (const [id, file] of incoming)
  copyFileSync(file, join(destination, manifest[id].file));
writeFileSync(
  manifestPath,
  JSON.stringify(
    Object.fromEntries(
      Object.entries(manifest).sort(([a], [b]) => (a < b ? -1 : 1)),
    ),
    null,
    2,
  ) + "\n",
);
console.log(
  "Published",
  incoming.size,
  "models. Total",
  Object.keys(manifest).length,
);
