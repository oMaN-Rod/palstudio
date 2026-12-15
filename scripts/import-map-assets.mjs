// Publish a complete map bake. The table, model and scenery jobs can use
// separate output roots to keep a new parse from clearing their sidecars.
import { readFileSync, statSync, copyFileSync, mkdirSync } from "node:fs";
import { join, basename, dirname } from "node:path";
import { execFileSync } from "node:child_process";

const [, , tables, meshes = tables, scenery = tables, terrain = tables] =
  process.argv;
if (!tables) throw Error("Pass the parser output directory");
const assets = "frontend/static";
const copies = new Map();

function stage(src, dest) {
  if (!statSync(src).isFile() || !statSync(src).size)
    throw Error("Empty asset " + src);
  copies.set(dest, src);
}

for (const [name, folder, root] of [
  ["structure_meshes", "structures", meshes],
  ["map_object_meshes", "mapobjects", meshes],
  ["scenery_meshes", "scenery", scenery],
]) {
  const manifest = join(
    folder === "scenery" ? scenery : tables,
    name + ".json",
  );
  const data = JSON.parse(readFileSync(manifest, "utf8"));
  const keys = new Set(
    folder === "scenery"
      ? data.meshes.map((entry) => entry.name)
      : Object.values(data).flatMap((entry) => entry.parts.map((p) => p.mesh)),
  );
  if (!keys.size) throw Error("No meshes for " + name);
  const dir = join(root, "models", folder);
  for (const key of keys) {
    if (basename(key) !== key) throw Error("Unexpected mesh key " + key);
    stage(
      join(dir, key + ".glb"),
      join(assets, "models", folder, key + ".glb"),
    );
  }
  execFileSync(process.execPath, ["scripts/verify-game-models.mjs", dir], {
    stdio: "inherit",
  });
  stage(manifest, join("data/json", basename(manifest)));
}

for (const area of ["MainMap", "Tree"]) {
  const slug = area.toLowerCase();
  const stream = "scenery_instances_" + slug + ".bin";
  const bytes = readFileSync(join(scenery, stream));
  if (bytes.toString("ascii", 0, 4) !== "PSPS" || bytes.readUInt32LE(4) !== 1)
    throw Error("Unknown scenery stream " + stream);
  let offset = 12;
  for (let i = 0; i < bytes.readUInt32LE(8); i++) {
    const length = bytes.readUInt16LE(offset);
    offset += 2;
    const key = bytes.toString("utf8", offset, offset + length);
    if (!copies.has(join(assets, "models/scenery", key + ".glb")))
      throw Error("Missing scenery mesh " + key);
    offset += length;
  }
  if (!bytes.readUInt32LE(offset))
    throw Error("No scenery buckets for " + area);
  stage(join(scenery, stream), join(assets, "maps", stream));
  for (let z = 0; z <= 4; z++)
    for (let x = 0; x < 2 ** z; x++)
      for (let y = 0; y < 2 ** z; y++) {
        const tile = join(String(z), String(x), y + ".png");
        stage(
          join(terrain, "dem", area, "tiles", tile),
          join(assets, "maps/dem", slug, tile),
        );
      }
}

for (const [dest, src] of copies) {
  mkdirSync(dirname(dest), { recursive: true });
  copyFileSync(src, dest);
}
console.log("Published", copies.size, "map files");
