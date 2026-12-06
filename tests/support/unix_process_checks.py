"""Unix integration driver using only Python's standard library.

The Rust caller owns the temporary directory. All agent paths are isolated;
deadlines and process-group cleanup also apply when assertions fail.
"""

import errno
import fcntl
import json
import os
from pathlib import Path
import pty
import re
import resource
import select
import signal
import struct
import subprocess
import sys
import termios
import time


binary, root_arg, scenario = sys.argv[1:]
root = Path(root_arg)
env = dict(os.environ)
env.update(
    HOME=str(root), USERPROFILE=str(root),
    XDG_DATA_HOME=str(root / "data"), XDG_CONFIG_HOME=str(root / "config"),
    APPDATA=str(root / "data"), LOCALAPPDATA=str(root / "local-data"),
    CODEX_HOME=str(root / ".codex"), CLAUDE_CONFIG_DIR=str(root / ".claude"),
    PATH=str(root / "bin"), TERM="xterm-256color",
)


def export_args(target):
    return [binary, "--provider", "universal", "--view", "shared-session",
            "--export-json", str(target)]


def check_interrupted_export():
    control = root / "complete.json"
    subprocess.run(export_args(control), env=env, cwd=root, check=True,
                   capture_output=True, timeout=10)
    expected = json.loads(control.read_text())
    assert control.stat().st_size > 128
    target = root / "interrupted.json"

    def limit_file_size():
        resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
        resource.setrlimit(resource.RLIMIT_FSIZE, (128, 128))
        signal.signal(signal.SIGXFSZ,
                      signal.SIG_DFL if scenario == "export-signal" else signal.SIG_IGN)

    child = subprocess.run(export_args(target), env=env, cwd=root,
                           preexec_fn=limit_file_size, capture_output=True, timeout=10)
    assert child.returncode != 0, "injected write failure was reported as success"
    if scenario == "export-signal":
        assert child.returncode == -signal.SIGXFSZ, child
    else:
        assert child.returncode > 0 and b"Export failed" in child.stderr, child
    if target.exists():
        try:
            actual = json.loads(target.read_text())
        except (ValueError, UnicodeError) as error:
            raise AssertionError(
                f"{scenario}: final export contains {target.stat().st_size} partial bytes"
            ) from error
        assert actual == expected


def check_terminal():
    if scenario == "resume":
        fake = root / "bin" / "codex"
        fake.parent.mkdir(exist_ok=True)
        fake.write_text(
            f"#!{sys.executable}\n"
            "import sys, termios\n"
            "flags = termios.tcgetattr(0)[3]\n"
            "assert flags & termios.ICANON and flags & termios.ECHO\n"
            "assert sys.argv[1] == 'resume'\n"
            "assert sys.argv[-1] == '12345678-1234-4234-8234-123456789abc'\n"
            "print('CHILD_TERMINAL_RESTORED', flush=True)\n"
            "sys.exit(7)\n"
        )
        fake.chmod(0o755)

    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 120, 0, 0))
    transcript = bytearray()
    child = None

    def controlling_terminal():
        os.setsid()
        fcntl.ioctl(0, termios.TIOCSCTTY, 0)

    def read_once(timeout):
        if select.select([master], [], [], timeout)[0]:
            try:
                chunk = os.read(master, 65536)
            except OSError as error:
                if error.errno == errno.EIO:
                    return False
                raise
            if not chunk:
                return False
            transcript.extend(chunk)
            if b"\x1b[6n" in chunk:
                os.write(master, b"\x1b[1;1R")
            return True
        return False

    def expect(marker, start=0):
        deadline = time.monotonic() + 10
        def found():
            plain = re.sub(rb"\x1b\[[0-?]*[ -/]*[@-~]", b"", transcript[start:])
            return re.sub(rb"\s+", b"", marker) in re.sub(rb"\s+", b"", plain)
        while not found():
            assert time.monotonic() < deadline, (marker, bytes(transcript[-2000:]))
            assert child.poll() is None, (child.returncode, bytes(transcript[-2000:]))
            read_once(0.1)

    def send(data):
        start = len(transcript)
        os.write(master, data)
        return start

    try:
        supervisor = """
import subprocess, sys, termios
original = termios.tcgetattr(0)
app = subprocess.Popen([sys.argv[1]])
try:
    status = app.wait(timeout=30)
    assert termios.tcgetattr(0) == original, 'terminal attributes were not restored'
    print('TERMINAL_ATTRIBUTES_RESTORED', flush=True)
    sys.exit(status)
finally:
    if app.poll() is None:
        app.kill()
        app.wait(timeout=5)
"""
        child = subprocess.Popen([sys.executable, "-c", supervisor, binary], env=env, cwd=root,
                                 stdin=slave, stdout=slave, stderr=slave,
                                 preexec_fn=controlling_terminal)
        expect(b"Codex prompt")
        assert not termios.tcgetattr(slave)[3] & termios.ICANON
        assert b"\x1b[?1049h" in transcript, "alternate screen was not entered"
        if scenario == "quit":
            send(b"q")
        elif scenario == "safe-hotkeys":
            expect(b"Confirmation", send(b"d"))
            expect(b"Action cancelled.", send(b"\r"))
            expect(b"Codex answer", send(b"\r"))
            expect(b"Keyboard help", send(b"?"))
            expect(b"Search text:", send(b"?/"))
            expect(b"1/1", send(b"ANSWER\r"))
            send(b"qq")
        elif scenario == "confirm-ctrl-c":
            expect(b"Confirmation", send(b"d"))
            send(b"\x03")
        elif scenario == "viewer-search-ctrl-c":
            expect(b"Codex answer", send(b"\r"))
            expect(b"Search text:", send(b"/"))
            send(b"\x03")
        elif scenario == "viewer-search":
            start = send(b"\r")
            expect(b"Codex answer", start)
            expect(b"Date: 2024-01-02 03:04", start)
            expect(b"Search text:", send(b"\x06"))
            expect(b"1/1", send(b"ANSWER\r"))
            expect(b"Search text:", send(b"/"))
            expect(b"No matches", send(b"not-present\r"))
            send(b"qq")
        elif scenario == "viewer-date-export":
            expect(b"Codex answer", send(b"\r"))
            start = send(b"e")
            expect(b"Export dialogue", start)
            expect(b"Full export", start)
            send(b"f")
            expect(b"Invalid date", send(b"2024-99-99\r"))
            send(b"\x7f" * len("2024-99-99"))
            expect(b"Exported to:", send(b"2024-01-02..2024-01-02\r"))
            exports = list((root / "Desktop" / "antigravity_exports").glob("*.md"))
            assert len(exports) == 1, exports
            result = exports[0].read_text()
            assert "Codex prompt" in result and "Codex answer" in result
            assert "PRIVATE_OLDER_MESSAGE" not in result
            assert "Exported messages:** 2" in result
            assert "2024-01-02" in exports[0].name
            send(b"q")
        elif scenario == "resize":
            for rows, columns in [(8, 25), (40, 140)]:
                start = len(transcript)
                fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, columns, 0, 0))
                os.kill(child.pid, signal.SIGWINCH)
                deadline = time.monotonic() + 10
                cursor = f"\x1b[{rows};1H".encode()
                while cursor not in transcript[start:]:
                    assert time.monotonic() < deadline, bytes(transcript[start:][-1000:])
                    read_once(0.1)
            expect(b"Search keyword or ID:", send(b"/"))
            send(b"\x03")
        elif scenario == "resume":
            start = send(b"o")
            expect(b"CHILD_TERMINAL_RESTORED", start)
            expect(b"Session finished", start)
            assert transcript.count(b"\x1b[?1049h") >= 2
            assert not termios.tcgetattr(slave)[3] & termios.ICANON
            send(b"q")
        else:
            raise AssertionError(f"Unknown scenario: {scenario}")

        deadline = time.monotonic() + 10
        while child.poll() is None:
            assert time.monotonic() < deadline, "TUI did not exit"
            read_once(0.1)
        drain_deadline = time.monotonic() + 2
        while time.monotonic() < drain_deadline and read_once(0):
            pass
        assert child.returncode == 0, bytes(transcript[-2000:])
        assert b"TERMINAL_ATTRIBUTES_RESTORED" in transcript
        assert b"\x1b[?1049l" in transcript, "alternate screen was not left"
        assert b"\x1b[?25h" in transcript, "cursor was not restored"
    finally:
        os.close(master)
        os.close(slave)
        if child is not None:
            try:
                os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            child.wait(timeout=5)


if scenario.startswith("export-"):
    check_interrupted_export()
else:
    check_terminal()
print(f"{scenario}: passed")
