// Run from PalStudio with the parser's processed directory as the first argument.
import { readdirSync, readFileSync, writeFileSync, existsSync } from "node:fs";
import { basename, join } from "node:path";
import { createRequire } from "node:module";
const sharp = createRequire(
  new URL("../frontend/package.json", import.meta.url),
)("sharp");
const root = process.argv[2];
const read = (filename) => JSON.parse(readFileSync(filename, "utf8"));
const rows = (table) => read(join(root, "catalog", table + ".json"))[0].Rows;
const images = "frontend/src/lib/assets/img";
const textures = join(root, "art/textures");
const inventory = new Map();
const wanted = new Set();
for (const path of readdirSync(textures, { recursive: true })) {
  if (!path.endsWith(".png")) continue;
  const icon = basename(path, ".png").toLowerCase();
  if (inventory.has(icon)) throw Error("Ambiguous icon " + icon);
  inventory.set(icon, join(textures, path));
  if (path.includes("/PalIcon/") && icon.endsWith("_icon_normal"))
    wanted.add(icon);
}
for (const name of ["items", "buildings", "pals", "technologies"]) {
  for (const { icon } of Object.values(read("data/json/" + name + ".json"))) {
    if (icon && icon.startsWith("t_")) wanted.add(icon);
  }
}
const skins = {};
const models = read(join(root, "catalog/skin_models.json"));
const icons = rows("DT_PalCharacterIconDataTable_SkinOverride_Common");
for (const [id, skin] of Object.entries(rows("DT_SkinDataTable_Common"))) {
  const icon = icons[id].Icon.AssetPathName.split(".").pop().toLowerCase();
  if (!inventory.has(icon)) throw Error("Missing skin icon " + icon);
  wanted.add(icon);
  if (models[id]?.length !== 1) throw Error("Ambiguous skin mesh " + id);
  // Mirror PalMeshCatalog's NPC naming rule for Zoe's shared outfit.
  const raw = basename(models[id][0]).replace(/^SK_/, "").toLowerCase();
  const model = raw === "npc_grassboss001_skin001" ? "grassboss_skin001" : raw;
  skins[id] = { target: skin.TargetPalName, icon, model };
}
// Skip minor WebP compression noise when refreshing an existing portrait.
// Compare composited pixels so transparent padding cannot trigger a rewrite.
async function thumbnail(file) {
  return sharp(file)
    .resize(48, 48)
    .flatten({ background: "#777" })
    .raw()
    .toBuffer();
}
async function changed(source, output) {
  const [a, b] = await Promise.all([thumbnail(source), thumbnail(output)]);
  if (a.length !== b.length) return true;
  let difference = 0;
  for (let i = 0; i < a.length; i++) difference += Math.abs(a[i] - b[i]);
  return difference / a.length > 3;
}

let written = 0;
for (const icon of wanted) {
  const output = join(images, icon + ".webp");
  if (
    existsSync(output) &&
    (!inventory.has(icon) || !(await changed(inventory.get(icon), output)))
  )
    continue;
  if (!inventory.has(icon)) throw Error("Missing texture " + icon);
  await sharp(inventory.get(icon)).webp({ quality: 90 }).toFile(output);
  written++;
}
writeFileSync(
  "data/json/pal_skins.json",
  JSON.stringify(skins, null, 2) + "\n",
);
console.log(
  "Imported",
  written,
  "new or updated icons and",
  Object.keys(skins).length,
  "skin records",
);
