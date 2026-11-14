"""A minimal OpenID Connect provider for tests/e2e/auth.sh: discovery,
an authorize endpoint that signs in `oidc@example.com` at once, a token
endpoint and userinfo. Never use outside tests."""
import json, sys, urllib.parse
from http.server import BaseHTTPRequestHandler, HTTPServer

PORT = int(sys.argv[1])
ISSUER = f"http://127.0.0.1:{PORT}"


class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def send_json(self, obj):
        body = json.dumps(obj).encode()
        self.send_response(200)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        u = urllib.parse.urlparse(self.path)
        q = dict(urllib.parse.parse_qsl(u.query))
        if u.path == "/.well-known/openid-configuration":
            return self.send_json({
                "issuer": ISSUER,
                "authorization_endpoint": f"{ISSUER}/authorize",
                "token_endpoint": f"{ISSUER}/token",
                "userinfo_endpoint": f"{ISSUER}/userinfo",
                "code_challenge_methods_supported": ["S256"],
            })
        if u.path == "/authorize":
            to = q["redirect_uri"] + "?" + urllib.parse.urlencode({"code": "test-code", "state": q.get("state", "")})
            self.send_response(302)
            self.send_header("location", to)
            self.end_headers()
            return
        if u.path == "/userinfo":
            if self.headers.get("authorization") != "Bearer test-access":
                self.send_response(401)
                self.end_headers()
                return
            return self.send_json({"sub": "u-1", "email": "oidc@example.com", "email_verified": True, "name": "Olive Idc"})
        self.send_response(404)
        self.end_headers()

    def do_POST(self):
        n = int(self.headers.get("content-length", "0"))
        form = dict(urllib.parse.parse_qsl(self.rfile.read(n).decode()))
        if self.path == "/token" and form.get("code") == "test-code":
            return self.send_json({"access_token": "test-access", "token_type": "Bearer", "expires_in": 300})
        self.send_response(400)
        self.end_headers()


HTTPServer(("127.0.0.1", PORT), H).serve_forever()
