#!/usr/bin/env node
// Linux adapter for the parser's static, indexed GLBs. Use the same meshoptimizer
// codec as the map viewer. A probe without -c must remain readable by PalWebExporter.
import { readFileSync, writeFileSync } from "node:fs";
import {
  MeshoptEncoder,
  MeshoptSimplifier,
  MeshoptDecoder,
} from "../frontend/node_modules/meshoptimizer/index.js";

await Promise.all([
  MeshoptEncoder.ready,
  MeshoptSimplifier.ready,
  MeshoptDecoder.ready,
]);
const args = process.argv.slice(2);
const option = (key) =>
  args.includes(key) ? args[args.indexOf(key) + 1] : undefined;
const compressed = args.includes("-c");
const ratio = Number(option("-si") ?? 1);
const error = Number(option("-se") ?? 0.001);
const file = readFileSync(option("-i"));
const end = 20 + file.readUInt32LE(12);
const doc = JSON.parse(file.subarray(20, end));
const bin = file.subarray(end + 8);
const views = [],
  accessors = [],
  chunks = [];
const ext = "EXT_meshopt_compression";
let offset = 0,
  fallback = 0;
function append(data) {
  const start = offset;
  const pad = (4 - (data.length % 4)) % 4;
  chunks.push(data, Buffer.alloc(pad));
  offset += data.length + pad;
  return start;
}
function read(index) {
  const a = doc.accessors[index];
  const view = doc.bufferViews[a.bufferView];
  const type = {
    5121: Uint8Array,
    5123: Uint16Array,
    5125: Uint32Array,
    5126: Float32Array,
  }[a.componentType];
  const dim = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4 }[a.type];
  const size = type.BYTES_PER_ELEMENT * dim;
  const start = (view.byteOffset ?? 0) + (a.byteOffset ?? 0);
  const result = new type(a.count * dim);
  const bytes = Buffer.from(result.buffer);
  for (let i = 0; i < a.count; i++) {
    const pos = start + i * (view.byteStride ?? size);
    if (bin.copy(bytes, i * size, pos, pos + size) !== size)
      throw Error("Short accessor");
  }
  return result;
}
function store(index, data, mode) {
  const a = {
    ...doc.accessors[index],
    byteOffset: 0,
    bufferView: views.length,
  };
  const dim = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4 }[a.type];
  a.count = data.length / dim;
  const bytes = new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
  const stride = data.BYTES_PER_ELEMENT * dim;
  const view = {
    buffer: 0,
    byteLength: bytes.length,
    target: mode === "TRIANGLES" ? 34963 : 34962,
  };
  if (compressed) {
    const encoded = MeshoptEncoder.encodeGltfBuffer(
      bytes,
      a.count,
      stride,
      mode,
      0,
    );
    const decoded = new Uint8Array(bytes.length);
    MeshoptDecoder.decodeGltfBuffer(decoded, a.count, stride, encoded, mode);
    if (mode === "ATTRIBUTES" && !Buffer.from(decoded).equals(bytes))
      throw Error("Codec mismatch");
    view.buffer = 1;
    view.byteOffset = fallback;
    fallback += Math.ceil(bytes.length / 4) * 4;
    view.extensions = {
      [ext]: {
        buffer: 0,
        byteOffset: append(encoded),
        byteLength: encoded.length,
        byteStride: stride,
        count: a.count,
        mode,
      },
    };
  } else view.byteOffset = append(bytes);
  views.push(view);
  if (mode === "TRIANGLES") {
    delete a.min;
    delete a.max;
  }
  return accessors.push(a) - 1;
}
for (const mesh of doc.meshes)
  for (const prim of mesh.primitives) {
    const indices = read(prim.indices);
    const positions = read(prim.attributes.POSITION);
    let triangles = Uint32Array.from(indices);
    if (ratio < 1 && indices.length > 3) {
      const target = Math.max(3, Math.floor((indices.length * ratio) / 3) * 3);
      const [result] = MeshoptSimplifier.simplify(
        triangles,
        positions,
        3,
        target,
        error,
      );
      if (result.length) triangles = result;
    }
    for (const i of triangles)
      if (i >= positions.length / 3) throw Error("Invalid index");
    prim.indices = store(
      prim.indices,
      indices.constructor.from(triangles),
      "TRIANGLES",
    );
    for (const [key, index] of Object.entries(prim.attributes))
      prim.attributes[key] = store(index, read(index), "ATTRIBUTES");
  }
for (const image of doc.images ?? []) {
  const view = doc.bufferViews[image.bufferView];
  const start = view.byteOffset ?? 0;
  image.bufferView =
    views.push({
      buffer: 0,
      byteLength: view.byteLength,
      byteOffset: append(bin.subarray(start, start + view.byteLength)),
    }) - 1;
}
doc.bufferViews = views;
doc.accessors = accessors;
doc.buffers = [{ byteLength: offset }];
if (compressed) {
  (doc.extensionsUsed ??= []).push(ext);
  (doc.extensionsRequired ??= []).push(ext);
  doc.buffers.push({
    byteLength: fallback,
    extensions: { [ext]: { fallback: true } },
  });
}
const json = Buffer.from(JSON.stringify(doc));
const padded = Math.ceil(json.length / 4) * 4;
const header = Buffer.alloc(28 + padded, 32);
header.write("glTF");
header.writeUInt32LE(2, 4);
header.writeUInt32LE(header.length + offset, 8);
header.writeUInt32LE(padded, 12);
header.write("JSON", 16);
json.copy(header, 20);
header.writeUInt32LE(offset, 20 + padded);
header.write("BIN\0", 24 + padded);
writeFileSync(option("-o"), Buffer.concat([header, ...chunks]));
