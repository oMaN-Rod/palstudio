// Synchronize save and wiki skill IDs with the reflected EPalWazaID enum.
import { readFileSync, writeFileSync } from "node:fs";
const entries = JSON.parse(readFileSync(process.argv[2], "utf8"));
const names = new Set(entries.map(([, name]) => name));
if (
  entries.at(-1)?.[1] !== "MAX" ||
  names.size !== entries.length ||
  entries.some(
    ([id, name], index) => id !== index || !/^[A-Za-z_]\w*$/.test(name),
  )
)
  throw Error("Invalid EPalWazaID table");
const skills = JSON.parse(readFileSync("data/json/active_skills.json", "utf8"));
for (const key of Object.keys(skills)) {
  if (!names.has(key.replace(/^EPalWazaID::/, "")))
    throw Error("Unknown skill " + key);
}
const file = "frontend/src/lib/utils/pals.ts";
const before = readFileSync(file, "utf8");
const pattern = /export enum WazaID \{[^}]*\}/;
if (!pattern.test(before)) throw Error("WazaID enum not found");
const rows = entries.map(([id, name]) => "\t" + name + " = " + id + ",");
writeFileSync(
  file,
  before.replace(pattern, "export enum WazaID {\n" + rows.join("\n") + "\n}"),
);
