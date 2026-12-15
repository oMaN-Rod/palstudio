// Validate every generated GLB before publishing the corresponding manifest.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { createRequire } from "node:module";
import { MeshoptDecoder } from "../frontend/node_modules/meshoptimizer/index.js";

const sharp = createRequire(
  new URL("../frontend/package.json", import.meta.url),
)("sharp");
await MeshoptDecoder.ready;
const dir = process.argv[2];
let images = 0,
  triangles = 0,
  models = 0;
const files = readdirSync(dir).filter((name) => name.endsWith(".glb"));
if (!files.length) throw Error("No models at " + dir);
for (const file of files) {
  const raw = readFileSync(join(dir, file));
  try {
    if (
      raw.toString("ascii", 0, 4) !== "glTF" ||
      raw.readUInt32LE(4) !== 2 ||
      raw.readUInt32LE(8) !== raw.length
    )
      throw Error("Invalid GLB header");
    const end = 20 + raw.readUInt32LE(12);
    const doc = JSON.parse(raw.subarray(20, end));
    const bin = raw.subarray(end + 8);
    if (bin.length !== raw.readUInt32LE(end))
      throw Error("Invalid binary chunk size");
    const views = doc.bufferViews.map((view) => {
      const codec = view.extensions?.EXT_meshopt_compression;
      const source = codec ?? view;
      const start = source.byteOffset ?? 0;
      const bytes = bin.subarray(start, start + source.byteLength);
      if (bytes.length !== source.byteLength || source.buffer !== 0)
        throw Error("Invalid buffer view");
      if (!codec) return bytes;
      const decoded = Buffer.alloc(codec.count * codec.byteStride);
      if (decoded.length !== view.byteLength)
        throw Error("Unexpected decoded size");
      MeshoptDecoder.decodeGltfBuffer(
        decoded,
        codec.count,
        codec.byteStride,
        bytes,
        codec.mode,
        codec.filter,
      );
      return decoded;
    });
    for (const image of doc.images ?? []) {
      await sharp(views[image.bufferView]).raw().toBuffer();
      images++;
    }
    for (const node of doc.nodes)
      if (node.skin != null) throw Error("Unexpected skin binding");
    if (!doc.meshes?.length) throw Error("Missing meshes");
    for (const mesh of doc.meshes)
      for (const primitive of mesh.primitives) {
        const pos = doc.accessors[primitive.attributes.POSITION];
        const index = doc.accessors[primitive.indices];
        if (!pos.count || !index.count || index.count % 3)
          throw Error("Invalid triangle list");
        const size = { 5121: 1, 5123: 2, 5125: 4 }[index.componentType];
        const bytes = views[index.bufferView];
        for (let i = 0; i < index.count; i++) {
          const value = bytes.readUIntLE(
            (index.byteOffset ?? 0) + i * size,
            size,
          );
          if (value >= pos.count) throw Error("Index outside vertex buffer");
        }
        for (const id of Object.values(primitive.attributes)) {
          const a = doc.accessors[id];
          if (a.count !== pos.count) throw Error("Attribute length mismatch");
          if (a.componentType !== 5126) continue;
          const components = { VEC2: 2, VEC3: 3, VEC4: 4 }[a.type];
          const stride =
            doc.bufferViews[a.bufferView].byteStride ?? components * 4;
          for (let i = 0; i < a.count; i++)
            for (let j = 0; j < components; j++) {
              const val = views[a.bufferView].readFloatLE(
                (a.byteOffset ?? 0) + i * stride + j * 4,
              );
              if (!Number.isFinite(val))
                throw Error("Non-finite vertex attribute");
            }
        }
        triangles += index.count / 3;
      }
    models++;
  } catch (err) {
    console.error(file, err.message);
    process.exitCode = 1;
  }
}
console.log(dir, { models, triangles, images });
