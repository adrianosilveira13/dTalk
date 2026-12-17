"""Negative HTTP tests. Does not open files, contact another host or stop the guide."""

from http.client import HTTPConnection
import sys

PORT = 47683 if "--instalado" in sys.argv else 47684
HOST = f"127.0.0.1:{PORT}"
ORIGIN = "http://" + HOST


def request(method, path, status, *, host=HOST, origin=None, extras=None):
    conn = HTTPConnection("127.0.0.1", PORT, timeout=4)
    conn.putrequest(method, path, skip_host=True)
    conn.putheader("Host", host)
    if origin:
        conn.putheader("Origin", origin)
    for name, value in extras or ():
        conn.putheader(name, value)
    conn.putheader("Connection", "close")
    conn.endheaders()
    response = conn.getresponse()
    content = response.read()
    assert response.status == status, (method, path, status, response.status)
    if status == 404:
        assert content == b"404"
    if method == "HEAD":
        assert not content
    csp = response.getheader("Content-Security-Policy")
    assert all(rule in csp for rule in ("connect-src 'none'", "frame-ancestors 'none'",
                                       "form-action 'self'", "default-src 'none'"))
    assert "unsafe-" not in csp
    assert response.getheader("Cache-Control") == "no-store"
    assert not response.getheader("Access-Control-Allow-Origin")
    assert response.getheader("X-Fluxo-Guide") == "1"
    conn.close()


if __name__ == "__main__":
    for route in ("/", "/metricas", "/protocol", "/pacotes", "/p2p", "/medicoes", "/testes"):
        request("HEAD", route, 200)
    request("GET", "/", 404, host="remote.invalid")
    request("GET", "/", 404, extras=[("Host", HOST)])
    for path in ("/../Cargo.toml", "/%2e%2e/perfil.json", "/metricas.json", "/Fluxo.exe",
                 "/pacotes/", "/?file=perfil.json", "/.git/config", "/C:/Windows"):
        request("GET", path, 404)
    actions = ("instalador", "executavel", "portatil", "repositorio", "bundle", "fonte",
               "protocolo", "relay", "somas")
    for path in ["/encerrar", *("/mostrar-" + action for action in actions)]:
        request("GET", path, 404)
        request("POST", path, 404)
        request("POST", path, 404, origin="null")
        request("POST", path, 404, origin="https://remote.invalid")
        request("POST", path, 404, origin=ORIGIN, extras=[("Origin", ORIGIN)])
        request("POST", path, 404, origin=ORIGIN, host="remote.invalid")
    request("POST", "/mostrar-perfil", 404, origin=ORIGIN)
    request("POST", "/mostrar-instalador?path=other.exe", 404, origin=ORIGIN)
    request("GET", "/p2p", 200)
    print("Local guide checks passed, including access and action restrictions")
