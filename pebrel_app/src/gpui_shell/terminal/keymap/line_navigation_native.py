"""Exercise production-encoded Command arrows in isolated native Zsh and Vim PTYs."""
from pathlib import Path
import errno
import os
import select
import shutil
import sys
import tempfile
import time

sys.path.insert(0, sys.argv[1])
from scripts.tests.test_shell_integration import ShellSession

left, right, application_left = (bytes.fromhex(value) for value in sys.argv[2:])
zsh, vim = shutil.which("zsh"), shutil.which("vim")
assert zsh and vim, "native line navigation requires both Zsh and Vim"


def drain(session, timeout=0.02):
    # A real terminal reads while its child repaints or exits. Waiting only on
    # files/process state can leave a native editor blocked on its PTY output.
    if not select.select([session.master], [], [], timeout)[0]:
        return
    try:
        session.output += os.read(session.master, 65536)
    except OSError as error:
        if error.errno != errno.EIO:
            raise


def wait_file(path, expected, session):
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        if path.is_file() and path.read_text().strip() == expected:
            return
        drain(session)
    actual = path.read_text() if path.is_file() else "missing"
    raise AssertionError(f"Native editor marker {path.name}: expected {expected!r}, got {actual!r}")


with tempfile.TemporaryDirectory(prefix="pebrel-command-arrows-") as name:
    home = Path(name)
    # User startup files, editor preferences and prior bindings stay isolated.
    shell = ShellSession(zsh, home, ["-f"], {"PS1": "QA_PROMPT> "})
    try:
        shell.wait(b"QA_PROMPT> ")
        os.write(shell.master, b"print -r -- mid" + left + b"printf 'BEGIN:'; " + right + b"dle\n")
        shell.wait(b"BEGIN:middle")
    finally:
        shell.close()

    document = home / "document.txt"
    document.write_text("mark 41 tail\n", encoding="utf-8")
    editor = ShellSession(vim, home, ["-Nu", "NONE", "-U", "NONE", "-i", "NONE", "-n",
        "--cmd", "autocmd VimEnter * call writefile(['ready'], 'vim-ready.txt')", str(document)], {})
    try:
        editor.wait(b"mark 41 tail")
        assert any(sequence in editor.output for sequence in (b"\x1b[?1049h", b"\x1b[?1047h", b"\x1b[?47h")), "Vim did not enter the alternate screen"
        assert b"\x1b[?1h" in editor.output, "Vim did not select application cursor mode"
        wait_file(home / "vim-ready.txt", "ready", editor)
        os.write(editor.master, b"gg0w:call writefile([string(col('.'))], 'cursor.txt')\r")
        wait_file(home / "cursor.txt", "6", editor)
        os.write(editor.master, application_left + b":wq!\r")
        deadline = time.monotonic() + 8
        while editor.process.poll() is None and time.monotonic() < deadline:
            drain(editor)
        assert editor.process.poll() is not None, f"Vim did not exit: {editor.output[-4000:]!r}"
        assert editor.process.returncode == 0, "Vim failed to write its document"
        content = document.read_text(encoding="utf-8")
        assert content == "mark 41 tail\n", f"Command-left changed Vim's document: {content!r}"
    finally:
        editor.close()
print("Zsh line start/end and Vim alternate-screen document preservation passed")
