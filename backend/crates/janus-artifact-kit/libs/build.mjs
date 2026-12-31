// Makes the libraries in this folder again from the packages they come from, each pinned to a version and
// the hash npm has for it: `node build.mjs`, after changing a version or a file of `added/`. Nothing of
// a package is run. A page keeps the address of a library for as long as it exists, so a version that would
// draw an old page differently gets a name of its own beside the old one instead of taking its place.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const PACKAGES = {
  "chart.js": ["4.6.3", "MIT", "sha512-KbF9XJ3USE/eqhh5yNJh5fNIu/yDtVabYaNk2SueG86wpmN4XPAp+EAiOsTMQWdvnhUEDfvqd3RJuM37cWEKXg=="],
  mermaid: ["11.17.2", "MIT", "sha512-V6K3C8EBdEsPFZXSKMJe6ppQOENxuHARr9GvHX4hh47lAbhMRD9qf4oEK7LoaRQxULMa80/qt5gHO73aCleBBg=="],
  marked: ["18.4.2", "MIT", "sha512-EHujIgGWudiac7qfNcbxZNaxyQej0dGsZhcxGzbnO4HeqaAntrvOnVE5RGrDRMMLjnmooblSINei/xD05Ma0wQ=="],
  katex: ["0.19.1", "MIT", "sha512-jG8uKntjSEcm2EpQOh0XturpPuuC9r3Sq5HLHdsFdWZT27E672SF19QEi+of0/YeOy15lDgRhKvr5614uRrEfA=="],
  react: ["18.3.1", "MIT", "sha512-wS+hAgJShR0KhEvPJArfuPVN1+Hz1t0Y6n5jLrGQbkb4urgPE/0Rve+1kMB1v/oWgHgm4WIcV+i7F2pTVj+2iQ=="],
  "react-dom": ["18.3.1", "MIT", "sha512-5m4nQKp+rZRb09LNH59GM4BxTh9251/ylbKIbpe7TpGxfJ+9kv6BLkLBXIjjspbgbnIBNqlI23tRnTWT0snUIw=="],
  lucide: ["1.93.0", "ISC", "sha512-oDmaNKZzOVLNzbzG/YlXIU8MsieGkblMnVbrFfOlejSOIlktr9sDNnDfYqPTZY+8TotuUn+7Qq87JSmvN+I0sg=="],
  "@tailwindcss/browser": ["4.3.5", "MIT", "sha512-jm+efl1BzNaCMLSd1gSApQjaXYbuiwUtJLVPA2JVEZqN1MluOlZLR2LVnWvokY9B6Di1uJKq4SGMS/rupr0kbg=="],
  sucrase: ["3.35.1", "MIT", "sha512-DhuTmvZWux4H1UOnWMB3sk0sbaCVOoQZjv8u1rDoTV0HTdGem9hkAZtl4JZy8P2z4Bg0nT+YMeOFyVr4zcG5Tw=="],
  "ts-interface-checker": ["0.1.13", "Apache-2.0", "sha512-Y/arvbn+rrz3JCKl9C4kVNfTfSm2/mEp5FSz5EsZSANGPSlQrpRI5M4PKF+mJnE52jOO90PnPSc3Ur3bTQw0gA=="],
  "lines-and-columns": ["1.2.4", "MIT", "sha512-7ylylesZQ/PV29jhEDl3Ufjo6ZX7gCqJr5F7PKrqc93v7fzSymt1BpwEU8nAUXs8qzzvqhbjhK5QZg6Mt/HkBg=="],
  "@highlightjs/cdn-assets": ["11.13.0", "BSD-3-Clause", "sha512-MLjGCvvXhQmBPuCFA0UWl7FGwL8mAsHASG6XJ2PdEq2ZGy/bVwEZRejnUIWzvfbtxUFR0ULNYU0jaw6pHjYJPg=="],
  "@fontsource-variable/inter": ["5.3.2", "OFL-1.1", "sha512-uCZvVMkXSHx/ZIfx4ahVFFH1iyI+Lm2utPI5X12NXXfoAjWBm50tC6N9clm5vBrAl0Fm0sa5Vrnr1qYGcEs67A=="],
  "@fontsource-variable/jetbrains-mono": ["5.3.1", "OFL-1.1", "sha512-vMT6GZLekHGSS+WxmiIcIiA7rStudDPKVMNezDVonS/8cVB12vyF0bhGAHWWBJuTq4c8VYf36/N+eMLhlPsQBg=="],
};

const work = mkdtempSync(join(tmpdir(), "artifact-libs-"));
const dir = (name) => join(work, name.replace("/", "+"));
const take = async ([name, [version, , integrity]]) => {
  const url = `https://registry.npmjs.org/${name}/-/${name.split("/").pop()}-${version}.tgz`;
  const tgz = Buffer.from(await (await fetch(url)).arrayBuffer());
  const got = `sha512-${createHash("sha512").update(tgz).digest("base64")}`;
  if (got !== integrity) throw new Error(`${name}@${version}: the hash is ${got}`);
  mkdirSync(dir(name));
  const file = `${dir(name)}.tgz`;
  writeFileSync(file, tgz);
  execFileSync("tar", ["-xzf", file, "-C", dir(name), "--strip-components=1"]);
};

const read = (name, path) => readFileSync(join(dir(name), path), "utf8");
const added = (...names) => names.map((n) => readFileSync(join(here, "added", n), "utf8")).join("\n");
// A source map is not shipped, and a single-file copy of a page puts a library inside a <script>.
const script = (...parts) => {
  const text = parts.map((p) => p.replace(/\n?\/\/# sourceMappingURL=.*\s*$/, "")).join("\n;\n");
  return text.replace(/<\/(script)/gi, "<\\/$1").replace(/<!--/g, "\\x3C!--");
};
const put = (name, text) => writeFileSync(join(here, `${name}.gz`), gzipSync(Buffer.from(text), { level: 9 }));

// Sucrase comes as CommonJS files alone: those that compile, in one script. A source map and the
// program around it are never asked for.
const sucrase = () => {
  const files = {};
  const walk = (at) => {
    for (const e of readdirSync(at, { withFileTypes: true })) {
      const path = join(at, e.name);
      if (e.isDirectory() && !["esm", "types"].includes(e.name)) walk(path);
      else if (e.name.endsWith(".js") && !["cli.js", "register.js"].includes(e.name)) files[`/${relative(join(dir("sucrase"), "dist"), path)}`] = readFileSync(path, "utf8");
    }
  };
  walk(join(dir("sucrase"), "dist"));
  files["/ts-interface-checker/index.js"] = read("ts-interface-checker", "dist/index.js");
  files["/ts-interface-checker/types.js"] = read("ts-interface-checker", "dist/types.js");
  files["/ts-interface-checker/util.js"] = read("ts-interface-checker", "dist/util.js");
  files["/lines-and-columns.js"] = read("lines-and-columns", "build/index.js");
  files["/@jridgewell/gen-mapping.js"] = "";
  const modules = Object.entries(files).map(([path, code]) => `${JSON.stringify(path)}: function (module, exports, require) {${code}\n}`);
  return `(() => {
const files = {${modules.join(",\n")}};
const made = {};
const load = (from, name) => {
  const at = name[0] === "." ? new URL(name, "file://" + from).pathname : "/" + name;
  const path = [at, at + ".js", at + "/index.js"].find((p) => p in files);
  if (!path) throw new Error("Sucrase: no " + at);
  if (!made[path]) {
    const module = (made[path] = { exports: {} });
    files[path](module, module.exports, (n) => load(path, n));
  }
  return made[path].exports;
};
globalThis.Sucrase = load("/", "./index");
})();`;
};

try {
  await Promise.all(Object.entries(PACKAGES).map(take));
  put("chart.js", script(read("chart.js", "dist/chart.umd.min.js"), added("theme.js", "chart.js")));
  put("mermaid.js", script(read("mermaid", "dist/mermaid.min.js"), added("theme.js", "mermaid.js")));
  put("marked.js", script(read("marked", "lib/marked.umd.js"), added("marked.js")));
  put("katex.js", script(read("katex", "dist/katex.min.js"), read("katex", "dist/contrib/auto-render.min.js"), added("katex.js")));
  put("katex.css", read("katex", "dist/katex.min.css").replace(/,url\([^)]*\) format\("(?:woff|truetype)"\)/g, ""));
  put("react.js", script(read("react", "umd/react.production.min.js")));
  put("react-dom.js", script(read("react-dom", "umd/react-dom.production.min.js")));
  put("jsx.js", script(sucrase(), added("jsx.js")));
  put("lucide.js", script(read("lucide", "dist/umd/lucide.min.js"), added("lucide.js")));
  put("highlight.js", script(read("@highlightjs/cdn-assets", "highlight.min.js"), added("highlight.js")));
  put("tailwind.js", script(read("@tailwindcss/browser", "dist/index.global.js")));
  mkdirSync(join(here, "fonts"), { recursive: true });
  const font = (name, path, as) => writeFileSync(join(here, "fonts", as), readFileSync(join(dir(name), path)));
  font("@fontsource-variable/inter", "files/inter-latin-wght-normal.woff2", "Inter.woff2");
  font("@fontsource-variable/jetbrains-mono", "files/jetbrains-mono-latin-wght-normal.woff2", "JetBrainsMono.woff2");
  for (const f of readdirSync(join(dir("katex"), "dist/fonts"))) if (f.endsWith(".woff2")) font("katex", `dist/fonts/${f}`, f);
  const licenses = Object.entries(PACKAGES).map(([name, [version, license]]) => {
    const file = readdirSync(dir(name)).find((f) => /^licen[cs]e/i.test(f));
    return `--- ${name} ${version} (${license}) ---\n\n${read(name, file).trim()}`;
  });
  licenses.push(`--- magpie, https://github.com/yetone/magpie (MIT): added/marked.js ---\n\n${readFileSync(join(here, "magpie.LICENSE"), "utf8").trim()}`);
  writeFileSync(join(here, "LICENSES.txt"), `The libraries and fonts in this folder, and the licenses they come under. Made by build.mjs.\n\n${licenses.join("\n\n\n")}\n`);
} finally {
  rmSync(work, { recursive: true, force: true });
}
