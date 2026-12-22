#!/usr/bin/env python3
"""Black-box smoke tests for the `windows-native --test-mode` control surface.

Runs the real executable with `--test-mode` in isolated temp data directories,
unique loopback ports and fresh tokens. No mouse, no keyboard, no focus.

Usage:
    cargo build --manifest-path windows-native/Cargo.toml --features test-control
    python windows-native/scripts/test-control-smoke.py --exe windows-native/target/debug/windows-native.exe
"""

from __future__ import annotations

import argparse
import json
import os
import secrets
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import uuid

PROTOCOL = "smsbridge-test/1"
READY_TIMEOUT = 25.0
SHUTDOWN_TIMEOUT = 10.0


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def port_is_free(port: int) -> bool:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        try:
            s.bind(("127.0.0.1", port))
            return True
        except OSError:
            return False


def http(
    port: int,
    method: str,
    path: str,
    token: str | None,
    body: dict | bytes | None = None,
    content_type: str | None = "application/json",
    timeout: float = 10.0,
) -> tuple[int | None, dict]:
    url = f"http://127.0.0.1:{port}/test/v1{path}"
    headers: dict[str, str] = {}
    if token is not None:
        headers["X-SMSBridge-Test-Token"] = token
    data: bytes | None = None
    if body is not None:
        data = body if isinstance(body, bytes) else json.dumps(body).encode("utf-8")
        if content_type is not None:
            headers["Content-Type"] = content_type
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return resp.status, json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as err:
        raw = err.read().decode("utf-8", "replace")
        try:
            return err.code, json.loads(raw)
        except Exception:
            return err.code, {"_raw": raw}
    except Exception as err:  # connection refused / reset while starting or exiting
        return None, {"_error": repr(err)}


class Instance:
    def __init__(
        self,
        exe: str,
        *,
        port: int | None = None,
        data_dir: str | None = None,
        token: str | None = None,
        args: list[str] | None = None,
    ) -> None:
        self.exe = exe
        self.port = port if port is not None else free_port()
        self.token = token if token is not None else secrets.token_hex(32)
        self.owns_dir = data_dir is None
        self.data_dir = data_dir if data_dir is not None else tempfile.mkdtemp(prefix="smsbridge-test-")
        self.stderr_path = os.path.join(
            tempfile.gettempdir(), f"smsbridge-test-stderr-{self.port}-{uuid.uuid4().hex}.log"
        )
        self._stderr = open(self.stderr_path, "wb")
        env = os.environ.copy()
        env["SMSBRIDGE_TEST_TOKEN"] = self.token
        env["SMSBRIDGE_TEST_PORT"] = str(self.port)
        env["SMSBRIDGE_TEST_DATA_DIR"] = self.data_dir
        cmd = [exe, "--test-mode", *(args or [])]
        self.proc = subprocess.Popen(
            cmd,
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=self._stderr,
        )

    def state(self) -> tuple[int | None, dict]:
        return http(self.port, "GET", "/state", self.token)

    def action(self, action: str, args: dict | None = None, *, token: str | None = None) -> tuple[int | None, dict]:
        use_token = self.token if token is None else token
        return http(self.port, "POST", "/actions", use_token, {"action": action, "args": args or {}})

    def wait_ready(self, timeout: float = READY_TIMEOUT) -> dict:
        deadline = time.time() + timeout
        last: dict = {}
        while time.time() < deadline:
            if self.proc.poll() is not None:
                raise AssertionError(
                    f"process exited early with code {self.proc.returncode}; stderr={self.stderr_text()!r}"
                )
            status, body = self.state()
            if status == 200:
                return body
            last = {"status": status, "body": body}
            time.sleep(0.1)
        raise AssertionError(f"test-mode did not become ready in {timeout}s: {last}")

    def shutdown(self) -> tuple[int, float]:
        started = time.time()
        status, body = http(self.port, "POST", "/shutdown", self.token, {})
        assert status == 200, f"shutdown expected 200, got {status}: {body}"
        assert body.get("ok") is True and body.get("shutting_down") is True, body
        assert body.get("protocol") == PROTOCOL, body
        try:
            code = self.proc.wait(timeout=SHUTDOWN_TIMEOUT)
        except subprocess.TimeoutExpired:
            raise AssertionError(f"process did not exit within {SHUTDOWN_TIMEOUT}s after shutdown")
        return code, time.time() - started

    def stderr_text(self) -> str:
        try:
            self._stderr.flush()
        except Exception:
            pass
        try:
            with open(self.stderr_path, "rb") as fh:
                return fh.read().decode("utf-8", "replace")
        except OSError:
            return ""

    def cleanup(self, remove_dir: bool = True) -> None:
        if self.proc.poll() is None:
            try:
                http(self.port, "POST", "/shutdown", self.token, {}, timeout=1.0)
            except Exception:
                pass
            try:
                self.proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                try:
                    self.proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    pass
        try:
            self._stderr.close()
        except Exception:
            pass
        try:
            os.remove(self.stderr_path)
        except OSError:
            pass
        if remove_dir and self.owns_dir and os.path.isdir(self.data_dir):
            shutil.rmtree(self.data_dir, ignore_errors=True)


def assert_no_secret_in_stderr(inst: Instance, extra: list[str] | None = None) -> None:
    text = inst.stderr_text()
    for secret in [inst.token, inst.token.upper()] + (extra or []):
        assert secret not in text, f"stderr leaked sentinel {secret!r}: {text!r}"


# --------------------------------------------------------------------- tests


def smoke_boot_state_and_shutdown(exe: str) -> None:
    inst = Instance(exe)
    try:
        state = inst.wait_ready()
        assert state.get("ok") is True, state
        assert state.get("protocol") == PROTOCOL, state
        assert state.get("pid") == inst.proc.pid, (state.get("pid"), inst.proc.pid)
        assert state.get("action_seq") == 0, state
        ui = state.get("ui", {})
        assert ui.get("page") == "main", ui
        assert ui.get("query") == "", ui
        assert ui.get("theme") == "dark", ui
        assert abs(float(ui.get("ui_scale", 0)) - 1.1) < 1e-9, ui
        settings = state.get("settings", {})
        for key in [
            "theme", "lang", "uiScale", "dateRange", "syncIntervalMin", "pullDays",
            "keepDays", "notifyNew", "syncOnStart", "closeToTray",
        ]:
            assert key in settings, f"missing settings.{key}: {settings}"
        assert settings.get("theme") == "dark", settings
        assert state.get("phones") == [], state.get("phones")
        assert state.get("stats") == {"phones": 0, "messages": 0}, state.get("stats")
        assert state.get("sync", {}).get("running") is False, state.get("sync")
        # State is a redacted whitelist: never tokens, webhooks or SMS bodies.
        flat = json.dumps(state)
        for forbidden in ["token", "tokenEnc", "tokenRaw", "webhook", "body"]:
            assert forbidden not in flat, f"state leaked key {forbidden!r}: {flat}"

        code, elapsed = inst.shutdown()
        assert code == 0, f"shutdown exit code {code}, stderr={inst.stderr_text()!r}"
        assert elapsed < SHUTDOWN_TIMEOUT, elapsed
        deadline = time.time() + 2.0
        while not port_is_free(inst.port) and time.time() < deadline:
            time.sleep(0.05)
        assert port_is_free(inst.port), f"port {inst.port} still bound after exit"
        assert_no_secret_in_stderr(inst)
        # Temp data directory must be cleanable by the script.
        shutil.rmtree(inst.data_dir)
        assert not os.path.exists(inst.data_dir)
        inst.owns_dir = False
    finally:
        inst.cleanup()


def smoke_auth_and_error_codes(exe: str) -> None:
    inst = Instance(exe)
    try:
        inst.wait_ready()
        status, body = http(inst.port, "GET", "/state", None)
        assert status == 401 and body["error"]["code"] == "unauthorized", (status, body)
        assert inst.token not in json.dumps(body), "401 echoed the token"
        wrong = secrets.token_hex(32)
        status, body = http(inst.port, "GET", "/state", wrong)
        assert status == 401 and body["error"]["code"] == "unauthorized", (status, body)
        assert wrong not in json.dumps(body), "401 echoed the presented token"
        # Uppercase token is accepted.
        status, body = http(inst.port, "GET", "/state", inst.token.upper())
        assert status == 200 and body["ok"] is True, (status, body)

        status, body = inst.action("sync.all")
        assert status == 400 and body["error"]["code"] == "unknown_action", (status, body)
        assert body["protocol"] == PROTOCOL and body["ok"] is False, body
        status, body = inst.action("nav.open", {"page": "nope"})
        assert status == 400 and body["error"]["code"] == "bad_request", (status, body)
        status, body = inst.action("app.ping", {"unexpected": 1})
        assert status == 400 and body["error"]["code"] == "bad_request", (status, body)
        status, body = http(inst.port, "GET", "/nope", inst.token)
        assert status == 404 and body["error"]["code"] == "not_found", (status, body)
        status, body = http(inst.port, "GET", "/actions", inst.token)
        assert status == 405 and body["error"]["code"] == "method_not_allowed", (status, body)
        status, body = http(inst.port, "POST", "/actions", inst.token, b"{", "text/plain")
        assert status == 415 and body["error"]["code"] == "unsupported_media_type", (status, body)
        status, body = http(inst.port, "POST", "/actions", inst.token, b"{")
        assert status == 400 and body["error"]["code"] == "bad_request", (status, body)

        # Failed actions never advance action_seq.
        status, state = inst.state()
        assert state["action_seq"] == 0, state["action_seq"]
        code, _ = inst.shutdown()
        assert code == 0
        assert_no_secret_in_stderr(inst)
    finally:
        inst.cleanup()


def smoke_navigation_query_theme(exe: str) -> None:
    data_dir = tempfile.mkdtemp(prefix="smsbridge-test-")
    inst = Instance(exe, data_dir=data_dir)
    try:
        state = inst.wait_ready()
        assert state["action_seq"] == 0

        # app.ping increments the sequence without changing state.
        status, body = inst.action("app.ping")
        assert status == 200, (status, body)
        assert body["result"] == {"pong": True}, body
        assert body["action_seq"] == 1, body
        status, state = inst.state()
        assert state["action_seq"] == 1 and state["ui"]["page"] == "main", state

        # Navigation across all four pages.
        for page in ["settings", "devices", "add_phone", "main", "settings"]:
            status, body = inst.action("nav.open", {"page": page})
            assert status == 200, (page, status, body)
            assert body["result"] == {"page": page}, (page, body)
            status, state = inst.state()
            assert state["ui"]["page"] == page, (page, state["ui"])
        assert state["action_seq"] == 6, state["action_seq"]

        # view.query: Unicode chars + digits round-trip immediately.
        secret_query = "验证码 836291"
        status, body = inst.action("view.query", {"text": secret_query})
        assert status == 200, (status, body)
        assert body["result"] == {"query": secret_query}, body
        status, state = inst.state()
        assert state["ui"]["query"] == secret_query, state["ui"]
        assert state["ui"]["page"] == "settings", state["ui"]
        # 200 chars accepted, 201 rejected without incrementing seq.
        two_hundred = "测" * 200
        status, body = inst.action("view.query", {"text": two_hundred})
        assert status == 200 and body["result"]["query"] == two_hundred, (status, body)
        seq_before = body["action_seq"]
        status, body = inst.action("view.query", {"text": "测" * 201})
        assert status == 400 and body["error"]["code"] == "bad_request", (status, body)
        status, body = inst.action("view.query", {"text": "bad\nline"})
        assert status == 400 and body["error"]["code"] == "bad_request", (status, body)
        status, state = inst.state()
        assert state["action_seq"] == seq_before, (state["action_seq"], seq_before)
        assert state["ui"]["query"] == two_hundred, state["ui"]

        # settings.set theme + uiScale, reflected in state and persisted.
        status, body = inst.action("settings.set", {"key": "theme", "value": "light"})
        assert status == 200, (status, body)
        assert body["result"] == {"key": "theme", "value": "light"}, body
        status, body = inst.action("settings.set", {"key": "uiScale", "value": 1.3})
        assert status == 200, (status, body)
        assert body["result"] == {"key": "uiScale", "value": 1.3}, body
        status, state = inst.state()
        assert state["ui"]["theme"] == "light", state["ui"]
        assert abs(state["ui"]["ui_scale"] - 1.3) < 1e-9, state["ui"]
        assert state["settings"]["theme"] == "light", state["settings"]
        assert abs(state["settings"]["uiScale"] - 1.3) < 1e-9, state["settings"]

        # Theme whitelist and scale range, without incrementing action_seq.
        for bad_action, args in [
            ("settings.set", {"key": "theme", "value": "neon"}),
            ("settings.set", {"key": "uiScale", "value": 0.5}),
            ("settings.set", {"key": "uiScale", "value": 9}),
            ("settings.set", {"key": "uiScale", "value": "1.2"}),
            ("settings.set", {"key": "lang", "value": "en"}),
            ("settings.set", {"key": "autoStart", "value": True}),
            ("nav.open", {"page": "pair"}),
            ("view.query", {"text": 42}),
            ("view.query", {"text": "ok", "extra": {}}),
            ("export.csv", {}),
            ("sync.all", {}),
            ("app.clear", {}),
            ("app.update", {}),
            ("open.dir", {}),
        ]:
            status, body = inst.action(bad_action, args)
            assert status == 400, (bad_action, args, status, body)
            expected = "unknown_action" if bad_action in {
                "export.csv", "sync.all", "app.clear", "app.update", "open.dir"
            } else "bad_request"
            assert body["error"]["code"] == expected, (bad_action, args, body)
        status, state = inst.state()
        assert state["action_seq"] == seq_before + 2, (state["action_seq"], seq_before)
        assert state["ui"]["theme"] == "light" and abs(state["ui"]["ui_scale"] - 1.3) < 1e-9

        code, _ = inst.shutdown()
        assert code == 0, f"exit {code}, stderr={inst.stderr_text()!r}"
        # The query sentinel and token must never appear in stderr.
        assert_no_secret_in_stderr(inst, [secret_query, two_hundred, "836291"])
    finally:
        inst.cleanup(remove_dir=False)

    # Restart on the same data dir: theme and uiScale persisted.
    inst2 = Instance(exe, data_dir=data_dir)
    try:
        state = inst2.wait_ready()
        assert state["ui"]["theme"] == "light", state["ui"]
        assert abs(state["ui"]["ui_scale"] - 1.3) < 1e-9, state["ui"]
        assert state["settings"]["theme"] == "light", state["settings"]
        assert abs(state["settings"]["uiScale"] - 1.3) < 1e-9, state["settings"]
        assert state["action_seq"] == 0, state["action_seq"]
        code, _ = inst2.shutdown()
        assert code == 0
        assert_no_secret_in_stderr(inst2)
    finally:
        inst2.cleanup(remove_dir=False)
        shutil.rmtree(data_dir, ignore_errors=True)


def two_instances_with_distinct_ports_and_dirs_run_concurrently(exe: str) -> None:
    first = Instance(exe)
    second = Instance(exe)
    try:
        s1 = first.wait_ready()
        s2 = second.wait_ready()
        assert s1["protocol"] == PROTOCOL and s2["protocol"] == PROTOCOL
        assert s1["pid"] != s2["pid"], (s1["pid"], s2["pid"])
        assert first.port != second.port

        # Each instance is independent and can be driven at the same time.
        status, _ = first.action("nav.open", {"page": "settings"})
        assert status == 200
        status, _ = second.action("nav.open", {"page": "devices"})
        assert status == 200
        _, a = first.state()
        _, b = second.state()
        assert a["ui"]["page"] == "settings", a["ui"]
        assert b["ui"]["page"] == "devices", b["ui"]

        # Interleaved actions on both.
        for i in range(1, 6):
            status, body = first.action("view.query", {"text": f"first-{i}"})
            assert status == 200 and body["action_seq"] == i + 1, body
            status, body = second.action("view.query", {"text": f"second-{i}"})
            assert status == 200 and body["action_seq"] == i + 1, body
        code1, _ = first.shutdown()
        assert code1 == 0
        # The second instance is still alive after the first one exits.
        status, body = second.state()
        assert status == 200 and body["ok"] is True, (status, body)
        code2, _ = second.shutdown()
        assert code2 == 0
        assert_no_secret_in_stderr(first, ["first-1"])
        assert_no_secret_in_stderr(second, ["second-1"])
    finally:
        first.cleanup()
        second.cleanup()


def same_port_second_instance_exits_3(exe: str) -> None:
    first = Instance(exe)
    try:
        first.wait_ready()
        second = Instance(exe, port=first.port)
        try:
            code = second.proc.wait(timeout=15)
            assert code == 3, f"second instance exit code {code}, stderr={second.stderr_text()!r}"
            stderr = second.stderr_text()
            assert "test_control_bind_failed" in stderr, stderr
            assert_no_secret_in_stderr(second)
        finally:
            second.cleanup()
        # The first instance is unaffected by the failed second one.
        status, body = first.state()
        assert status == 200 and body["ok"] is True, (status, body)
        code, _ = first.shutdown()
        assert code == 0
    finally:
        first.cleanup()


def config_errors_exit_2_without_window(exe: str) -> None:
    def run_bad(env_overrides: dict[str, str | None], args: list[str] | None = None) -> tuple[int, str]:
        env = os.environ.copy()
        created_dir = tempfile.mkdtemp(prefix="smsbridge-test-")
        env["SMSBRIDGE_TEST_TOKEN"] = secrets.token_hex(32)
        env["SMSBRIDGE_TEST_PORT"] = str(free_port())
        env["SMSBRIDGE_TEST_DATA_DIR"] = created_dir
        for key, value in env_overrides.items():
            if value is None:
                env.pop(key, None)
            else:
                env[key] = value
        proc = subprocess.run(
            [exe, "--test-mode", *(args or [])],
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=20,
        )
        shutil.rmtree(created_dir, ignore_errors=True)
        return proc.returncode, proc.stderr.decode("utf-8", "replace")

    good_token = secrets.token_hex(32)
    appdata = os.environ.get("APPDATA", "")
    prod_dir = os.path.join(appdata, "Windows SMS Bridge") if appdata else None
    cases: list[tuple[str, dict[str, str | None]]] = [
        ("missing token", {"SMSBRIDGE_TEST_TOKEN": None}),
        ("short token", {"SMSBRIDGE_TEST_TOKEN": "abc123"}),
        ("non-hex token", {"SMSBRIDGE_TEST_TOKEN": "z" * 64}),
        ("port too low", {"SMSBRIDGE_TEST_PORT": "80"}),
        ("port not a number", {"SMSBRIDGE_TEST_PORT": "abc"}),
        ("missing data dir", {"SMSBRIDGE_TEST_DATA_DIR": None}),
        ("relative data dir", {"SMSBRIDGE_TEST_DATA_DIR": "relative\\dir"}),
    ]
    if prod_dir:
        cases.append(("production data dir", {"SMSBRIDGE_TEST_DATA_DIR": prod_dir}))
        cases.append(("production data dir child", {"SMSBRIDGE_TEST_DATA_DIR": os.path.join(prod_dir, "nested")}))
    for label, overrides in cases:
        code, stderr = run_bad(overrides)
        assert code == 2, f"{label}: expected exit 2, got {code}, stderr={stderr!r}"
        assert "bad_test_config" in stderr, f"{label}: stderr={stderr!r}"
        for value in overrides.values():
            if value and len(value) >= 8:
                assert value not in stderr, f"{label}: stderr leaked the rejected value"
    # A valid token value must never show up in errors either.
    code, stderr = run_bad({"SMSBRIDGE_TEST_PORT": "1", "SMSBRIDGE_TEST_TOKEN": good_token})
    assert code == 2 and "bad_test_config" in stderr and good_token not in stderr


TESTS = [
    ("smoke_boot_state_and_shutdown", smoke_boot_state_and_shutdown),
    ("smoke_auth_and_error_codes", smoke_auth_and_error_codes),
    ("smoke_navigation_query_theme", smoke_navigation_query_theme),
    (
        "two_instances_with_distinct_ports_and_dirs_run_concurrently",
        two_instances_with_distinct_ports_and_dirs_run_concurrently,
    ),
    ("same_port_second_instance_exits_3", same_port_second_instance_exits_3),
    ("config_errors_exit_2_without_window", config_errors_exit_2_without_window),
]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, help="path to windows-native.exe built with --features test-control")
    parser.add_argument("--only", action="append", default=None, help="run only the named test(s)")
    args = parser.parse_args()
    if not os.path.isfile(args.exe):
        print(f"FAIL exe not found: {args.exe}", file=sys.stderr)
        return 2
    exe = os.path.abspath(args.exe)
    selected = [(name, fn) for name, fn in TESTS if not args.only or name in args.only]
    failures = 0
    for name, fn in selected:
        started = time.time()
        try:
            fn(exe)
        except Exception as err:  # noqa: BLE001 - report every failure with its test name
            failures += 1
            print(f"FAIL {name} ({time.time() - started:.1f}s): {err}")
        else:
            print(f"PASS {name} ({time.time() - started:.1f}s)")
    print(f"{len(selected) - failures}/{len(selected)} passed")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
