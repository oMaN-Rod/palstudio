// Run after a full parser pass. Keep curated app strings, presets, and model
// manifests separate. Rebuild breeding distances with PalStudio's solver.
import { readFileSync, writeFileSync, readdirSync, existsSync } from "node:fs";
import { join, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { execFileSync } from "node:child_process";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const target = join(root, "data/json");
const source = resolve(process.argv[2]);
const read = (path) => JSON.parse(readFileSync(path, "utf8"));
const files = new Map();
function stage(name, locale = "") {
  const path = join(target, locale, name);
  const data = read(
    join(source, locale === "l10n/id-id" ? "l10n/id" : locale, name),
  );
  if (!Object.keys(data).length) throw Error("Empty table " + path);
  if (name === "items.json") {
    // The game has placeholder translations here. Keep PalStudio's existing
    // corrections until the parser can supply these rows (commit 9a374f3a).
    const prior = read(path);
    for (const key of ["LargeBullet", "SniperRifle_Default"]) {
      if (!(key in data) && prior[key]) data[key] = prior[key];
    }
  }
  files.set(path, data);
}
const tables = [
  "active_skills",
  "ancient_ruins",
  "bosses",
  "breeding",
  "buildings",
  "camps",
  "dungeons",
  "effigies",
  "eggs_spawners",
  "elements",
  "fast_travel_points",
  "friendship",
  "items",
  "kinship_peach",
  "lab_research",
  "map_object_footprints",
  "missions",
  "notes",
  "pals",
  "passive_skills",
  "relics",
  "skill_fruits",
  "technologies",
  "towers",
];
for (const table of tables) stage(table + ".json");
// Use the same table set in every locale, including files missing from the previous release.
const localizedTables = readdirSync(join(target, "l10n", "en"));
for (const locale of readdirSync(join(target, "l10n"))) {
  for (const name of localizedTables) {
    if (name.endsWith(".json")) stage(name, "l10n/" + locale);
  }
}
for (const [path, data] of files) {
  if (existsSync(path) && JSON.stringify(read(path)) === JSON.stringify(data))
    continue;
  writeFileSync(path, JSON.stringify(data, null, 2) + "\n");
}
execFileSync(process.execPath, [join(root, "scripts/gen-breeding-data.mjs")], {
  stdio: "inherit",
});
