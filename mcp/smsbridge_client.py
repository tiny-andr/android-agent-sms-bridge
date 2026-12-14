"""SmsBridge client — talks to the HTTP API served by the android app on the phone.

Auth: every request is signed with HMAC-SHA256 using the token obtained at pairing.

    canonical = METHOD \n PATH \n RAW_QUERY_STRING \n TIMESTAMP_MS \n NONCE
"""

from __future__ import annotations

import hashlib
import hmac
import json
import os
import secrets
import socket
import time
import ssl
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Any

DEFAULT_CONFIG = Path(os.environ.get(
    "SMSBRIDGE_CONFIG",
    str(Path(__file__).resolve().parent / ".smsbridge.json"),
))
DEFAULT_URL = os.environ.get("SMSBRIDGE_URL", "")

# The phone serves HTTPS with a self-signed certificate. We do not trust the
# system CA store, we trust exactly this one file (certificate pinning).
CERT_FILE = Path(os.environ.get(
    "SMSBRIDGE_CERT",
    str(Path(__file__).resolve().parent / "smsbridge-cert.pem"),
))

# For anything that hands out a credential (the pairing request is the only
# one), a certificate that is merely pinned is not enough: the first talk to a
# phone is a trust-on-first-use and whoever answers first gets pinned. So the
# caller has to pass the SHA-256 shown on the phone's Pairing screen.
TLS_MISMATCH_MARKER = "tls_fingerprint_mismatch"

# `load_verify_locations` reads CERT_FILE as a trust anchor, i.e. as a CA, and
# OpenSSL then accepts any leaf that chains to it. The pinned file is a leaf
# whose private key ships inside the public APK, so without these strictness
# flags an attacker who unzips the APK can mint his own certificate *signed by
# the pinned one* (intermediate with basicConstraints) and be accepted. Verified
# on 2026-12-14 with Python 3.13 / OpenSSL 3: VERIFY_X509_STRICT rejects that
# chain, duplicates of the phone's own self-signed certificate still verify.
STRICT_FLAGS = ssl.VERIFY_X509_STRICT | ssl.VERIFY_X509_TRUSTED_FIRST

# The phone is on the LAN. Never route it through a system proxy: urllib would
# pick up HTTP_PROXY and a local proxy (Clash etc.) answers 502 for LAN hosts.
_opener: urllib.request.OpenerDirector | None = None


def _ssl_context(allow_unverified: bool = False) -> ssl.SSLContext:
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    ctx.check_hostname = False  # the phone IP changes; we pin the certificate instead
    if allow_unverified:
        ctx.verify_mode = ssl.CERT_NONE
        return ctx
    if not CERT_FILE.exists():
        raise SmsBridgeError(
            f"no pinned certificate yet ({CERT_FILE}). "
            "Run the pair command first: it fetches and stores the phone certificate."
        )
    ctx.verify_mode = ssl.CERT_REQUIRED
    _apply_pin(ctx)
    return ctx


def _apply_pin(ctx: ssl.SSLContext) -> None:
    """Trust CERT_FILE (and only it) with the strictness flags."""
    ctx.verify_flags = STRICT_FLAGS
    ctx.load_verify_locations(cafile=str(CERT_FILE))


# ------------------------------------------------------------------ fingerprints

def _normalize_fingerprint(value: str) -> str:
    """Only the hex digits: allows AA:BB, aa bb, SHA256 Fingerprint=… and plain hex."""
    return "".join(ch for ch in value.lower() if ch in "0123456789abcdef")


def canonical_fingerprint(value: str) -> str:
    """A user-supplied fingerprint as lowercase hex, or "" when it is not one.

    Anything that is not exactly 64 hex digits (colons, spaces and the
    `SHA256 Fingerprint=` prefix aside) is rejected rather than guessed at.
    """
    text = value or ""
    if "=" in text:
        text = text.rsplit("=", 1)[1]
    hex_digits = _normalize_fingerprint(text)
    if len(hex_digits) != 64:
        return ""
    return hex_digits


def _mismatch(expected: str, actual: str, where: str) -> SmsBridgeError:
    return SmsBridgeError(
        f"{TLS_MISMATCH_MARKER}: {where} certificate is "
        f"{_pretty_fingerprint(actual) or '(none)'} but the phone showed "
        f"{_pretty_fingerprint(expected)}. Someone may be answering for the phone; "
        "re-read the fingerprint on the phone's Pairing screen and retry. "
        "If nothing was pinned yet, nothing was saved."
    )


def _peer_certificate(base_url: str, timeout: float) -> tuple[str, bytes]:
    """(host, DER) of whoever answers `base_url`, without trusting it yet."""
    parsed = urllib.parse.urlparse(base_url)
    host = parsed.hostname
    if not host:
        raise SmsBridgeError(f"bad url: {base_url}")
    port = parsed.port or 8787
    ctx = _ssl_context(allow_unverified=True)
    try:
        with socket.create_connection((host, port), timeout=timeout) as sock:
            with ctx.wrap_socket(sock, server_hostname=host) as tls:
                der = tls.getpeercert(binary_form=True)
    except OSError as exc:
        raise SmsBridgeError(f"cannot reach {host}:{port}: {exc}") from None
    if not der:
        raise SmsBridgeError("the server presented no certificate")
    return host, der


def fetch_and_pin_certificate(base_url: str, timeout: float = 10.0) -> str:
    """TOFU: fetch the certificate the phone presents, pin it, return its SHA-256.

    This is the only moment the client talks to a server it does not trust yet.
    From then on every request is verified against CERT_FILE.
    """
    _host, der = _peer_certificate(base_url, timeout)
    _pin(der)
    return hashlib.sha256(der).hexdigest()


def _pin(der: bytes) -> None:
    """Store `der` as the trusted certificate and rebuild the opener around it."""
    CERT_FILE.write_text(ssl.DER_cert_to_PEM_cert(der), encoding="utf-8")
    _reset_opener()


def _unpin() -> None:
    """Forget a certificate that did not match the fingerprint the user typed."""
    try:
        CERT_FILE.unlink()
    except FileNotFoundError:
        pass
    _reset_opener()


def _reset_opener() -> None:
    global _opener
    _opener = None


def _get_opener() -> urllib.request.OpenerDirector:
    global _opener
    if _opener is None:
        _opener = urllib.request.build_opener(
            urllib.request.ProxyHandler({}),
            urllib.request.HTTPSHandler(context=_ssl_context()),
        )
    return _opener


class SmsBridgeError(RuntimeError):
    def __init__(self, message: str, status: int | None = None, payload: Any = None):
        super().__init__(message)
        self.status = status
        self.payload = payload or {}


@dataclass
class Credentials:
    base_url: str
    client_id: str
    token: str
    client_name: str = "agent"

    @classmethod
    def load(cls, path: Path | None = None) -> "Credentials":
        p = Path(path) if path else DEFAULT_CONFIG
        if not p.exists():
            raise SmsBridgeError(
                f"not paired yet: {p} missing. run: python smsctl.py pair --url URL --code CODE"
            )
        data = json.loads(p.read_text(encoding="utf-8"))
        return cls(
            base_url=data["base_url"],
            client_id=data["client_id"],
            token=data["token"],
            client_name=data.get("client_name", "agent"),
        )

    def save(self, path: Path | None = None) -> Path:
        p = Path(path) if path else DEFAULT_CONFIG
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(json.dumps({
            "base_url": self.base_url,
            "client_id": self.client_id,
            "token": self.token,
            "client_name": self.client_name,
        }, ensure_ascii=False, indent=2), encoding="utf-8")
        try:
            os.chmod(p, 0o600)
        except OSError:
            pass
        return p


def _http(method: str, url: str, headers: dict[str, str], body: bytes | None, timeout: float):
    req = urllib.request.Request(url, data=body, method=method)
    for k, v in headers.items():
        req.add_header(k, v)
    try:
        with _get_opener().open(req, timeout=timeout) as resp:
            raw = resp.read()
    except urllib.error.HTTPError as e:
        raw = e.read()
        try:
            payload = json.loads(raw.decode("utf-8"))
        except Exception:
            payload = {"raw": raw.decode("utf-8", "replace")}
        msg = payload.get("error", {}).get("message") if isinstance(payload, dict) else None
        raise SmsBridgeError(msg or f"HTTP {e.code}", status=e.code, payload=payload) from None
    except urllib.error.URLError as e:
        raise SmsBridgeError(f"cannot reach {url}: {e.reason}") from None
    return json.loads(raw.decode("utf-8"))


class SmsBridge:
    def __init__(self, creds: Credentials, timeout: float = 15.0):
        self.creds = creds
        self.timeout = timeout

    # ---------------------------------------------------------------- auth

    def _sign(self, method: str, path: str, query: str) -> dict[str, str]:
        ts = str(int(time.time() * 1000))
        nonce = secrets.token_hex(12)
        canonical = f"{method}\n{path}\n{query}\n{ts}\n{nonce}"
        sig = hmac.new(
            self.creds.token.encode("utf-8"), canonical.encode("utf-8"), hashlib.sha256
        ).hexdigest()
        return {
            "X-Client-Id": self.creds.client_id,
            "X-Timestamp": ts,
            "X-Nonce": nonce,
            "X-Signature": sig,
        }

    def _call(self, method: str, path: str, params: dict[str, Any] | None = None,
              body: dict[str, Any] | None = None) -> dict[str, Any]:
        query = urllib.parse.urlencode(params, doseq=True) if params else ""
        url = self.creds.base_url.rstrip("/") + path + (("?" + query) if query else "")
        headers = self._sign(method, path, query)
        raw_body = None
        if body is not None:
            raw_body = json.dumps(body).encode("utf-8")
            headers["Content-Type"] = "application/json"
        return _http(method, url, headers, raw_body, self.timeout)

    # ------------------------------------------------------------ endpoints

    def health(self) -> dict[str, Any]:
        return _http("GET", self.creds.base_url.rstrip("/") + "/v1/health", {}, None, self.timeout)

    def whoami(self) -> dict[str, Any]:
        return self._call("GET", "/v1/whoami")

    def sms(self, *, days: int | None = None, address: str | list[str] | None = None,
            slot: int | None = None, box: str = "inbox", limit: int = 50,
            offset: int = 0, since_id: int | None = None, q: str | None = None,
            purpose: str | None = None) -> dict[str, Any]:
        params: dict[str, Any] = {"box": box, "limit": limit}
        if days is not None:
            params["days"] = days
        if address:
            params["address"] = address if isinstance(address, str) else ",".join(address)
        if slot is not None:
            params["slot"] = slot
        if offset:
            params["offset"] = offset
        if since_id is not None:
            params["since_id"] = since_id
        if q:
            params["q"] = q
        if purpose:
            params["purpose"] = purpose
        return self._call("GET", "/v1/sms", params)

    def otp(self, *, address: str | None = None, days: int = 1,
            slot: int | None = None, limit: int = 10) -> dict[str, Any]:
        return self.sms(days=days, address=address, slot=slot, limit=limit, purpose="otp")

    def events(self, since_seq: int = 0) -> dict[str, Any]:
        return self._call("GET", "/v1/events", {"since_seq": since_seq})

    def stats(self, days: int = 7) -> dict[str, Any]:
        return self._call("GET", "/v1/stats", {"days": days})

    def revoke_self(self) -> dict[str, Any]:
        return self._call("POST", "/v1/revoke-self")


# ------------------------------------------------------------------ pairing

def _pretty_fingerprint(hex_digest: str) -> str:
    return " ".join(hex_digest[i:i + 2] for i in range(0, len(hex_digest), 2)).upper()


def pinned_fingerprint() -> str:
    """SHA-256 of the currently pinned certificate, lowercase hex."""
    pem = CERT_FILE.read_text(encoding="utf-8")
    der = ssl.PEM_cert_to_DER_cert(pem)
    return hashlib.sha256(der).hexdigest()


def pair(base_url: str, code: str, name: str = "agent", timeout: float = 15.0,
         config_path: Path | None = None, fingerprint: str | None = None) -> Credentials:
    """Pair with the phone, after checking that the phone is the one the user saw.

    The 6-digit code and the token it buys are credentials, so this call never
    accepts "whatever certificate answers first":

    * `fingerprint` given → the certificate presented by the answering host must
      hash to exactly that value. A mismatch raises before the code is sent, and
      a certificate pinned by this very attempt is discarded again.
    * nothing pinned yet and no `fingerprint` → refuse and print the fingerprint
      of the answering host, which the user compares with the phone and passes
      back. (Same contract as `ssh`: read the fingerprint, then confirm it.)
    * already pinned → the host must still answer with the pinned certificate.

    Every path that sends the code has just observed the answering certificate
    itself, over a connection verified against that exact certificate.
    """
    expected: str | None = None
    if fingerprint is not None:
        expected = canonical_fingerprint(fingerprint)
        if not expected:
            raise SmsBridgeError(
                f"bad fingerprint {fingerprint!r}: expected 64 hex digits "
                "(the value shown under “证书指纹” on the phone's Pairing screen), "
                "with or without ':' / spaces."
            )

    pinned_now = False
    try:
        if not CERT_FILE.exists():
            if expected is None:
                fp = fetch_and_pin_certificate(base_url, timeout)
                _unpin()  # nothing is trusted until the user confirms it
                raise SmsBridgeError(
                    "confirm the phone before pairing: the host at "
                    f"{base_url} presents certificate sha256 = {_pretty_fingerprint(fp)}. "
                    "Check that it matches the value under “证书指纹” on the phone's "
                    "Pairing screen (and that the app there was installed from a "
                    "trusted source), then run the pair command again with "
                    f"--fingerprint {fp} (or sms_pair with fingerprint=…)."
                )
            # Compare against the certificate that answers *right now*: a
            # pinned file from an earlier attempt proves nothing about this
            # chat. On a match the fetched certificate is pinned again, so the
            # pairing request itself already runs over the verified pin.
            pinned_now = True
            fp = fetch_and_pin_certificate(base_url, timeout)
            if fp != expected:
                raise _mismatch(expected, fp, "the answering host's")
        else:
            actual = pinned_fingerprint()
            if expected is not None and actual != expected:
                raise _mismatch(expected, actual, "the pinned")
            if expected is None:
                # No fingerprint given but something is pinned: the caller has
                # paired before. Say so when the host no longer answers with the
                # pinned certificate instead of failing with a raw SSL error.
                _host, der = _peer_certificate(base_url, timeout)
                seen = hashlib.sha256(der).hexdigest()
                if seen != actual:
                    raise _mismatch(actual, seen, "the answering host's")

        body = json.dumps({"code": code, "name": name}).encode("utf-8")
        resp = _http(
            "POST", base_url.rstrip("/") + "/v1/pair",
            {"Content-Type": "application/json"}, body, timeout,
        )
    except SmsBridgeError:
        if pinned_now:
            _unpin()
        raise
    if not resp.get("ok"):
        raise SmsBridgeError("pairing rejected", payload=resp)
    creds = Credentials(
        base_url=base_url.rstrip("/"),
        client_id=resp["client_id"],
        token=resp["token"],
        client_name=name,
    )
    creds.save(config_path)
    return creds
