// Janus's extension for Pi: registers the session's MCP servers with Pi's own MCP support. Janus
// hands them over in ACP's shape (`{ name, url, headers: [{ name, value }] }`) through the
// launcher, never through a file. See docs/interfaces/20261031-acp_integration.md#pi_launch.
export default function (pi) {
  const key = Symbol.for("janus.pi.mcpServers");
  const servers = globalThis[key] ?? [];
  delete globalThis[key];
  for (const s of servers) {
    const headers = Object.fromEntries((s.headers ?? []).map((h) => [h.name, h.value]));
    pi.registerMcpServer(s.name, { url: s.url, headers, exposure: "direct" });
  }
}
