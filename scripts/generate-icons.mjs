#!/usr/bin/env node
// Generates Tauri app icons from src-tauri/icons/icon.svg using the `sharp`
// library already installed in frontend/node_modules. Produces PNGs, a macOS
// .icns via iconutil, and a PNG-compressed Windows .ico.
import { createRequire } from "node:module";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";

const require = createRequire(import.meta.url);
const sharp = require(path.resolve("frontend/node_modules/sharp"));

const iconsDir = path.resolve("src-tauri/icons");
const svg = fs.readFileSync(path.join(iconsDir, "icon.svg"));

async function render(size) {
  return sharp(svg, { density: 300 }).resize(size, size).png().toBuffer();
}

function buildIco(pngs) {
  const count = pngs.length;
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(count, 4);
  const entries = [];
  let offset = 6 + 16 * count;
  for (const { size, data } of pngs) {
    const entry = Buffer.alloc(16);
    entry.writeUInt8(size >= 256 ? 0 : size, 0);
    entry.writeUInt8(size >= 256 ? 0 : size, 1);
    entry.writeUInt8(0, 2);
    entry.writeUInt8(0, 3);
    entry.writeUInt16LE(1, 4);
    entry.writeUInt16LE(32, 6);
    entry.writeUInt32LE(data.length, 8);
    entry.writeUInt32LE(offset, 12);
    entries.push(entry);
    offset += data.length;
  }
  return Buffer.concat([header, ...entries, ...pngs.map((p) => p.data)]);
}

async function main() {
  const sizes = [16, 32, 48, 64, 128, 256, 512, 1024];
  const buffers = {};
  for (const size of sizes) {
    buffers[size] = await render(size);
  }
  await sharp(buffers[1024]).toFile(path.join(iconsDir, "icon.png"));
  await sharp(buffers[32]).toFile(path.join(iconsDir, "32x32.png"));
  await sharp(buffers[128]).toFile(path.join(iconsDir, "128x128.png"));
  await sharp(buffers[256]).toFile(path.join(iconsDir, "128x128@2x.png"));

  const ico = buildIco(
    [16, 32, 48, 64, 128, 256].map((size) => ({ size, data: buffers[size] }))
  );
  fs.writeFileSync(path.join(iconsDir, "icon.ico"), ico);

  const iconset = fs.mkdtempSync(path.join(os.tmpdir(), "cartographer-icon-"));
  const iconsetDir = path.join(iconset, "icon.iconset");
  fs.mkdirSync(iconsetDir);
  const map = [
    ["icon_16x16.png", 16],
    ["icon_16x16@2x.png", 32],
    ["icon_32x32.png", 32],
    ["icon_32x32@2x.png", 64],
    ["icon_128x128.png", 128],
    ["icon_128x128@2x.png", 256],
    ["icon_256x256.png", 256],
    ["icon_256x256@2x.png", 512],
    ["icon_512x512.png", 512],
    ["icon_512x512@2x.png", 1024],
  ];
  for (const [name, size] of map) {
    fs.writeFileSync(path.join(iconsetDir, name), buffers[size]);
  }
  execFileSync("iconutil", [
    "-c",
    "icns",
    iconsetDir,
    "-o",
    path.join(iconsDir, "icon.icns"),
  ]);
  fs.rmSync(iconset, { recursive: true, force: true });
  console.log("Generated icons in", iconsDir);
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
