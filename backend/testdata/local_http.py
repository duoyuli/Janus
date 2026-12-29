"""The HTTP server the stand-ins here are."""

from http.server import ThreadingHTTPServer
from socketserver import TCPServer


class LocalServer(ThreadingHTTPServer):
    """Python's own asks the network for the name of its address as it starts, which nothing here uses. On GitHub's Intel Macs nobody answers for
    127.0.0.1: every start took 35 seconds."""

    def server_bind(self):
        TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address[:2]
