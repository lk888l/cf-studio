import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const source = process.argv[2];
if (!source) throw Error("请输入发布目录（包含 manifest.json 和已签名的 firmware.bin）");
const manifest = JSON.parse(readFileSync(join(source, "manifest.json"), "utf8"));
const image = readFileSync(join(source, "firmware.bin"));
const str = (position) =>
  image
    .subarray(position, position + 32)
    .toString("ascii")
    .split("\0")[0];
if (
  manifest.test_only === true ||
  manifest.product !== "espc3_integrated" ||
  manifest.target !== "esp32c3" ||
  !/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(manifest.version) ||
  image.length < 8192 ||
  image.length > 2 * 1024 * 1024 ||
  image.length % 4096 ||
  image[0] !== 0xe9 ||
  image.readUInt16LE(12) !== 5 ||
  image.readUInt32LE(32) !== 0xabcd5432 ||
  image[image.length - 4096] !== 0xe7 ||
  image[image.length - 4095] !== 2 ||
  str(48) !== manifest.version ||
  str(80) !== manifest.product ||
  manifest.size !== image.length ||
  manifest.sha256 !== createHash("sha256").update(image).digest("hex")
) {
  throw Error("固件发布清单、SHA-256 或签名应用格式无效");
}
const dest = resolve(here, "../src/assets/c3-ota");
mkdirSync(dest, { recursive: true });
writeFileSync(join(dest, "firmware.bin"), image);
writeFileSync(
  join(dest, "manifest.json"),
  JSON.stringify(
    {
      product: manifest.product,
      target: manifest.target,
      version: manifest.version,
      size: manifest.size,
      sha256: manifest.sha256,
    },
    null,
    2,
  ) + "\n",
);
console.log("GameBox " + manifest.version + " · " + image.length + " B · " + manifest.sha256);
