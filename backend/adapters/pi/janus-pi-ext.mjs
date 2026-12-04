// Janus's extension for Pi: registers the session's MCP servers with Pi's own MCP support, and on a
// custom API the endpoint's models (`janus-pi-gateway.mjs`). Janus hands both over through the
// launcher, never through a file: the servers in ACP's shape (`{ name, url, headers: [{ name,
// value }] }`). See docs/interfaces/20261031-acp_integration.md#pi_launch.
import { registerGateway } from "./janus-pi-gateway.mjs";

export default async function (pi) {
  const key = Symbol.for("janus.pi.mcpServers");
  const servers = globalThis[key] ?? [];
  delete globalThis[key];
  for (const s of servers) {
    const headers = Object.fromEntries((s.headers ?? []).map((h) => [h.name, h.value]));
    pi.registerMcpServer(s.name, { url: s.url, headers, exposure: "direct" });
  }
  const gateway = Symbol.for("janus.pi.provider");
  const provider = globalThis[gateway];
  delete globalThis[gateway];
  if (provider) await registerGateway(pi, provider);
}
