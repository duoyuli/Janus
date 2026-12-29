// Janus's launcher for Pi: pi-acp starts it with its own arguments (`--mode rpc …`); it adds the
// session's opening, which Janus puts in JANUS_PI_LAUNCH, and runs the Pi installed beside it in
// this process.
//
// - `--no-approve`: Pi skips what a repository's `.pi` folder would load (extensions, settings,
//   MCP servers, skills); context files such as AGENTS.md still load.
// - `-e janus-pi-ext.mjs`: registers the session's MCP servers (the board, the library router),
//   and on a custom API the endpoint's models (`janus-pi-gateway.mjs`).
// - `--skill`: the run's bundle of library skills.
// - `--append-system-prompt`: Janus's instructions and the person's standing rules.
//
// The opening and the custom API (JANUS_PI_PROVIDER: endpoint, format, key, default model) leave
// the environment before Pi starts, so the commands Pi runs never see them: the MCP servers, whose
// URLs carry the session's token, and the key reach the extension in this process only.
//
// What Pi writes ends a line at "\n" alone, as JSON lines do, but pi-acp reads them with
// `node:readline`, which also ends one at U+2028 and U+2029, and drops the pieces. Both leave here
// escaped, which reads as the same text. A model request that failed leaves in words pi-acp passes on
// (`janus-pi-report.mjs`).
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { reporter } from "./janus-pi-report.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const launch = JSON.parse(process.env.JANUS_PI_LAUNCH || "{}");
delete process.env.JANUS_PI_LAUNCH;
globalThis[Symbol.for("janus.pi.mcpServers")] = launch.mcpServers ?? [];
globalThis[Symbol.for("janus.pi.provider")] = process.env.JANUS_PI_PROVIDER ? JSON.parse(process.env.JANUS_PI_PROVIDER) : null;
delete process.env.JANUS_PI_PROVIDER;

const args = ["--no-approve", "-e", join(here, "janus-pi-ext.mjs")];
for (const skill of launch.skills ?? []) args.push("--skill", skill);
if (launch.system) args.push("--append-system-prompt", launch.system);

const write = process.stdout.write.bind(process.stdout);
const reported = reporter();
const escaped = (text) => text.replaceAll("\u2028", "\\u2028").replaceAll("\u2029", "\\u2029");
process.stdout.write = (chunk, ...rest) => write(typeof chunk === "string" ? escaped(reported(chunk)) : chunk, ...rest);

const cli = join(here, "node_modules", "@earendil-works", "pi-coding-agent", "dist", "bundle", "cli.js");
process.argv = [process.argv[0], cli, ...process.argv.slice(2), ...args];
await import(pathToFileURL(cli).href);
