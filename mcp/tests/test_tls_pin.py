"""Tests for the fixed security behaviour of the Python client (`mcp/`).

Focus: finding #4 of the 2026-12 security audit — the pairing handshake must
never hand the 6-digit code (and the token it buys) to a host that merely
answered first. Everything here is local: certificates are generated with
`cryptography`, a throwaway TLS server runs on 127.0.0.1, and the client's
module-level file paths are redirected into a temp dir.

Needs pytest and cryptography. Run from the repo root:

    python -m pytest mcp/tests -q
"""
from __future__ import annotations

import datetime
import hashlib
import json
import socket
import ssl
import sys
import threading
from pathlib import Path

import pytest
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import rsa
from cryptography.x509.oid import NameOID

# The client is a flat script module in mcp/, not an installed package.
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))


# --------------------------------------------------------------------- helpers

def _key():
    return rsa.generate_private_key(public_exponent=65537, key_size=2048)


def _name(cn: str) -> x509.Name:
    return x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, cn)])


def _validity(builder: x509.CertificateBuilder) -> x509.CertificateBuilder:
    now = datetime.datetime.now(datetime.timezone.utc)
    return builder.not_valid_before(now - datetime.timedelta(days=1)).not_valid_after(
        now + datetime.timedelta(days=3650)
    )


def self_signed(cn: str = "phone", *, ca: bool = True):
    """The phone's own certificate: self-signed, private key public in the APK."""
    key = _key()
    builder = (
        x509.CertificateBuilder()
        .subject_name(_name(cn))
        .issuer_name(_name(cn))
        .public_key(key.public_key())
        .serial_number(x509.random_serial_number())
        .add_extension(x509.BasicConstraints(ca=ca, path_length=None), critical=True)
    )
    return key, _validity(builder).sign(key, hashes.SHA256())


def der_fingerprint(cert: x509.Certificate) -> str:
    return hashlib.sha256(cert.public_bytes(serialization.Encoding.DER)).hexdigest()


def write_pem(cert: x509.Certificate, directory: Path, tag: str) -> Path:
    path = directory / f"{tag}.pem"
    path.write_bytes(cert.public_bytes(serialization.Encoding.PEM))
    return path


def write_key(key, directory: Path, tag: str) -> Path:
    path = directory / f"{tag}.key"
    path.write_bytes(
        key.private_bytes(
            serialization.Encoding.PEM,
            serialization.PrivateFormat.PKCS8,
            serialization.NoEncryption(),
        )
    )
    return path


class _TlsServer:
    """Serves one certificate plus the HTTP handler on 127.0.0.1:<random>."""

    def __init__(self, certfile: Path, keyfile: Path, handler):
        self.certfile = certfile
        self.keyfile = keyfile
        self._sock = socket.socket()
        self._sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self._sock.bind(("127.0.0.1", 0))
        self._sock.listen(16)
        self.port = self._sock.getsockname()[1]
        self._ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        self._ctx.load_cert_chain(certfile=str(certfile), keyfile=str(keyfile))
        self._handler = handler
        self._stop = False
        self._thread = threading.Thread(target=self._loop, daemon=True)
        self._thread.start()

    @property
    def url(self) -> str:
        return f"https://127.0.0.1:{self.port}"

    def _loop(self) -> None:
        while not self._stop:
            try:
                conn, _ = self._sock.accept()
            except OSError:
                return
            try:
                tls = self._ctx.wrap_socket(conn, server_side=True)
            except (ssl.SSLError, OSError):
                conn.close()
                continue
            threading.Thread(target=self._serve_one, args=(tls,), daemon=True).start()

    def _serve_one(self, tls: ssl.SSLSocket) -> None:
        try:
            while True:
                head = b""
                while b"\r\n\r\n" not in head:
                    chunk = tls.recv(4096)
                    if not chunk:
                        return
                    head += chunk
                headers, _, _rest = head.partition(b"\r\n\r\n")
                lines = headers.split(b"\r\n")
                length = 0
                for line in lines[1:]:
                    if line.lower().startswith(b"content-length:"):
                        length = int(line.split(b":", 1)[1].strip())
                body = _rest
                while len(body) < length:
                    more = tls.recv(length - len(body))
                    if not more:
                        break
                    body += more
                request = lines[0].decode() if lines else ""
                payload = self._handler(request, body)
                data = json.dumps(payload).encode()
                tls.sendall(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n"
                    + f"Content-Length: {len(data)}\r\nConnection: keep-alive\r\n\r\n".encode()
                    + data
                )
        except (ssl.SSLError, OSError):
            pass
        finally:
            try:
                tls.close()
            except OSError:
                pass

    def close(self) -> None:
        self._stop = True
        try:
            self._sock.close()
        except OSError:
            pass


def serve(tmp_path: Path, cert: x509.Certificate, key, handler) -> _TlsServer:
    tag = der_fingerprint(cert)[:12]
    return _TlsServer(
        write_pem(cert, tmp_path, f"serve-{tag}"),
        write_key(key, tmp_path, f"serve-{tag}"),
        handler,
    )


class PairRecorder:
    """Records what the answering host was asked, and what it handed out."""

    def __init__(self):
        self.requests: list[dict] = []

    def handler(self, request_line: str, body: bytes) -> dict:
        self.requests.append({"line": request_line, "body": body})
        if request_line.startswith("POST /v1/pair"):
            return {"ok": True, "client_id": "client-1", "token": "token-1"}
        return {"ok": True}

    def pair_bodies(self) -> list[bytes]:
        return [r["body"] for r in self.requests if r["line"].startswith("POST /v1/pair")]


# ---------------------------------------------------------------------- fixture

@pytest.fixture
def client(tmp_path, monkeypatch):
    """The real client module, with every path pointed into tmp_path."""
    import smsbridge_client as module

    monkeypatch.setattr(module, "CERT_FILE", tmp_path / "pinned.pem")
    monkeypatch.setattr(module, "DEFAULT_CONFIG", tmp_path / ".smsbridge.json")
    module._reset_opener()
    yield module
    module._reset_opener()


# ------------------------------------------------------------ fingerprint input

@pytest.mark.parametrize(
    "text",
    [
        "a" * 64,
        "A" * 64,
        ":".join(["AA", "BB", "CC"] + ["DD"] * 29),
        ":".join(["01"] * 32),
        " ".join(["01"] * 32),
        "SHA256 Fingerprint=" + ":".join(["0a"] * 32),
    ],
)
def test_fingerprint_input_is_normalised(client, text):
    normalized = client.canonical_fingerprint(text)
    assert len(normalized) == 64
    assert normalized == normalized.lower()
    assert all(c in "0123456789abcdef" for c in normalized)


@pytest.mark.parametrize(
    "text",
    ["", "   ", "abc", "z" * 64, "a" * 63, "a" * 65, "SHA256 Fingerprint="],
)
def test_bad_fingerprint_input_is_rejected_not_guessed(client, text):
    assert client.canonical_fingerprint(text) == ""


# ------------------------------------------------------------------- pairing

def test_pair_without_anything_pinned_reports_the_fingerprint_and_pairs_nothing(client, tmp_path):
    recorder = PairRecorder()
    key, cert = self_signed()
    server = serve(tmp_path, cert, key, recorder.handler)
    try:
        with pytest.raises(client.SmsBridgeError) as err:
            client.pair(server.url, "123456")
    finally:
        server.close()
    message = str(err.value)
    assert client._pretty_fingerprint(der_fingerprint(cert)) in message
    # The code never left the machine and nothing was pinned on trust.
    assert recorder.pair_bodies() == []
    assert not client.CERT_FILE.exists()
    assert not client.DEFAULT_CONFIG.exists()


def test_pair_with_the_matching_fingerprint_succeeds(client, tmp_path):
    recorder = PairRecorder()
    key, cert = self_signed()
    server = serve(tmp_path, cert, key, recorder.handler)
    try:
        creds = client.pair(
            server.url, "123456", name="agent", fingerprint=der_fingerprint(cert)
        )
    finally:
        server.close()
    assert creds.token == "token-1"
    assert json.loads(recorder.pair_bodies()[0])["code"] == "123456"
    assert client.CERT_FILE.exists()
    assert client.pinned_fingerprint() == der_fingerprint(cert)
    saved = json.loads(client.DEFAULT_CONFIG.read_text(encoding="utf-8"))
    assert saved["token"] == "token-1"


def test_pair_with_a_foreign_fingerprint_never_sends_the_code(client, tmp_path):
    """The audit's attack: someone else answers for the phone's address."""
    recorder = PairRecorder()
    impostor_key, impostor_cert = self_signed("phone")
    server = serve(tmp_path, impostor_cert, impostor_key, recorder.handler)
    expected = der_fingerprint(self_signed("real-phone")[1])
    try:
        with pytest.raises(client.SmsBridgeError) as err:
            client.pair(server.url, "123456", fingerprint=expected)
    finally:
        server.close()
    assert client.TLS_MISMATCH_MARKER in str(err.value)
    assert recorder.pair_bodies() == [], "the 6-digit code must not be sent"
    # The certificate that failed the check is not left pinned.
    assert not client.CERT_FILE.exists()
    assert not client.DEFAULT_CONFIG.exists()


def test_pair_with_a_malformed_fingerprint_never_talks_to_the_network(client, tmp_path):
    recorder = PairRecorder()
    key, cert = self_signed()
    server = serve(tmp_path, cert, key, recorder.handler)
    try:
        with pytest.raises(client.SmsBridgeError):
            client.pair(server.url, "123456", fingerprint="not-a-fingerprint")
    finally:
        server.close()
    assert recorder.requests == []


def test_re_pairing_against_another_phone_is_refused_before_the_code(client, tmp_path):
    recorder = PairRecorder()
    key, cert = self_signed()
    server = serve(tmp_path, cert, key, recorder.handler)
    other_key, other_cert = self_signed("another-phone")
    try:
        client.CERT_FILE.write_text(
            ssl.DER_cert_to_PEM_cert(other_cert.public_bytes(serialization.Encoding.DER)),
            encoding="utf-8",
        )
        client._reset_opener()
        with pytest.raises(client.SmsBridgeError) as err:
            client.pair(server.url, "123456")
    finally:
        server.close()
    assert client.TLS_MISMATCH_MARKER in str(err.value)
    assert recorder.pair_bodies() == []
    # The old pin stays: a refused pairing must not throw away a working one.
    assert client.pinned_fingerprint() == der_fingerprint(other_cert)


def test_pair_on_an_already_pinned_phone_proves_the_key_holder(client, tmp_path):
    recorder = PairRecorder()
    key, cert = self_signed()
    server = serve(tmp_path, cert, key, recorder.handler)
    try:
        client.pair(server.url, "111111", fingerprint=der_fingerprint(cert))
        client._reset_opener()  # force a brand-new context on the next request
        creds = client.pair(server.url, "222222")
    finally:
        server.close()
    assert creds.token == "token-1"
    assert [json.loads(b)["code"] for b in recorder.pair_bodies()] == ["111111", "222222"]
    # Re-pairing must not drop a working pin.
    assert client.CERT_FILE.exists()
    assert client.pinned_fingerprint() == der_fingerprint(cert)


# ---------------------------------------------- the pin is a certificate, not a CA

def _forged_certificate(phone_key, phone_cert, tmp_path):
    """A certificate an APK reader can mint: signed with the shipped private key.

    Returns (certfile holding [leaf, intermediate], keyfile for the leaf). The
    leaf is what an impostor serves; the intermediate exists because it is how
    the pinned certificate (with basicConstraints CA:TRUE) becomes usable as a
    CA for a certificate the attacker made.
    """
    mid_key = _key()
    mid = _validity(
        x509.CertificateBuilder()
        .subject_name(_name("forged intermediate"))
        .issuer_name(phone_cert.subject)
        .public_key(mid_key.public_key())
        .serial_number(x509.random_serial_number())
        .add_extension(x509.BasicConstraints(ca=True, path_length=None), critical=True)
        .add_extension(x509.AuthorityKeyIdentifier.from_issuer_public_key(phone_key.public_key()), critical=False)
    ).sign(phone_key, hashes.SHA256())
    leaf_key = _key()
    leaf = _validity(
        x509.CertificateBuilder()
        .subject_name(_name("phone"))
        .issuer_name(mid.subject)
        .public_key(leaf_key.public_key())
        .serial_number(x509.random_serial_number())
        .add_extension(x509.BasicConstraints(ca=False, path_length=None), critical=True)
        .add_extension(x509.AuthorityKeyIdentifier.from_issuer_public_key(mid_key.public_key()), critical=False)
    ).sign(mid_key, hashes.SHA256())
    chain = tmp_path / "forged-chain.pem"
    chain.write_bytes(
        leaf.public_bytes(serialization.Encoding.PEM)
        + mid.public_bytes(serialization.Encoding.PEM)
    )
    return leaf, chain, write_key(leaf_key, tmp_path, "forged-leaf")


def _handshake(port, flags, *, pinned_pem: Path):
    """One TLS handshake against 127.0.0.1:port; returns None or the error."""
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_REQUIRED
    if flags is not None:
        ctx.verify_flags = flags
    if pinned_pem is not None:
        ctx.load_verify_locations(cafile=str(pinned_pem))
    try:
        with socket.create_connection(("127.0.0.1", port), timeout=5) as raw:
            with ctx.wrap_socket(raw, server_hostname="127.0.0.1"):
                return None
    except ssl.SSLError as exc:
        return exc


def test_a_certificate_signed_by_the_pinned_key_is_rejected(client, tmp_path):
    """A certificate minted with the APK's key must not pass as the phone.

    Pinning a certificate through `load_verify_locations` makes OpenSSL treat it
    as a CA, so it also accepts a leaf that chains to it. The phone's private key
    is inside the public APK, so such a leaf is cheap to mint. `STRICT_FLAGS`
    refuses that chain (the pinned certificate is not a CA), and the phone's own
    certificate keeps verifying (`test_the_pinned_certificate_itself_still_works`).
    """
    phone_key, phone_cert = self_signed()
    _leaf, chain, keyfile = _forged_certificate(phone_key, phone_cert, tmp_path)
    pin = tmp_path / "pin.pem"
    pin.write_text(
        ssl.DER_cert_to_PEM_cert(phone_cert.public_bytes(serialization.Encoding.DER)),
        encoding="utf-8",
    )
    server = _TlsServer(chain, keyfile, PairRecorder().handler)
    try:
        # Precondition, so this test can never pass vacuously: with the old
        # flags (verify_flags=0) the very same chain is accepted.
        assert _handshake(server.port, 0, pinned_pem=pin) is None, (
            "the forged chain must be a real attack for this test to mean anything"
        )
        error = _handshake(server.port, client.STRICT_FLAGS, pinned_pem=pin)
        assert error is not None, "the forged chain was accepted"
        assert "certificate verify failed" in str(error)

        # And the client's own context (built by _ssl_context) is strict.
        client.CERT_FILE.write_text(pin.read_text(encoding="utf-8"), encoding="utf-8")
        client._reset_opener()
        assert client._ssl_context().verify_flags == client.STRICT_FLAGS
    finally:
        server.close()


def test_the_pinned_certificate_itself_still_works(client, tmp_path):
    key, cert = self_signed()
    client.CERT_FILE.write_text(
        ssl.DER_cert_to_PEM_cert(cert.public_bytes(serialization.Encoding.DER)),
        encoding="utf-8",
    )
    client._reset_opener()
    recorder = PairRecorder()
    server = serve(tmp_path, cert, key, recorder.handler)
    try:
        creds = client.pair(server.url, "123456")
    finally:
        server.close()
    assert creds.client_id == "client-1"
