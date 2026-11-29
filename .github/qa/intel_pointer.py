"""Run the same pointer fixtures at two product revisions with state observations."""
import json
import os
from pathlib import Path
import subprocess
import sys

REVISIONS = {
    "main": "d41783f24fc4dfa1dcd2980ffb7d5eaf86175798",
    "gif": "4d76ba327cf46c5d19b61c15851db25bbba052ba",
}
VIEW = Path("pebrel_app/src/gpui_shell/terminal/view")
DRAG = VIEW / "pointer/tests/application_mouse.rs"
CHORD = VIEW / "pointer/tests/shell_pointer.rs"
REPLY = VIEW / "shell_pointer.rs"
NAMES = {
    "drag": "gpui_shell::terminal::view::pointer::tests::application_mouse::application_drag_stays_with_the_original_pane",
    "chord": "gpui_shell::terminal::view::pointer::tests::shell_pointer::shell_pointer_powershell_uses_owned_native_chords_and_mode_aware_keys",
}


def replace(path, before, after, section=None):
    source = path.read_text()
    start = source.index(section) if section else 0
    end = source.find("\n#[gpui::test]", start + 1) if section else len(source)
    if end < 0:
        end = len(source)
    block = source[start:end]
    if block.count(before) != 1:
        raise ValueError(f"unexpected instrument point in {path}: {before}")
    path.write_text(source[:start] + block.replace(before, after) + source[end:])


def instrument():
    drag = "fn application_drag_stays_with_the_original_pane("
    before = "        window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());"
    replace(DRAG, before, """        let inspect = |stage: &str, window: &VisualTestContext| {
            panes[source].read_with(window, |view, _| {
                eprintln!("QA drag stage={stage} pane={source} columns={} grid_synced={} startup_ms={} pending={:?}",
                    view.cols, view.grid_synced, view.spawn_at.elapsed().as_millis(),
                    view.pending_resize.as_ref().map(|v| (v.cols, v.rows)));
            });
        };
        inspect("expected-column", &window);
""" + before + """
        inspect("down", &window);
        if std::env::var_os("PEBREL_QA_DELAY").is_some() && source == 0 {
            std::thread::sleep(std::time::Duration::from_millis(470));
        }""", drag)
    before = "        window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());"
    replace(DRAG, before, '        inspect("report-column", &window);\n' + before, drag)
    before = '            report(view, "pebrel_pointer", &format!("{owner}\\nutf8:20000\\n6\\nabcdef"), cx);'
    replace(CHORD, before, """            eprintln!("QA reply native_console={native_console}");
            if std::env::var_os("PEBREL_QA_DELAY").is_some() {
                std::thread::sleep(std::time::Duration::from_millis(1100));
            }
""" + before, "fn shell_pointer_powershell_uses_owned_native_chords_and_mode_aware_keys(")
    before = "        if !self.shell_pointer.pending.as_ref().is_some_and(|request| request.nonce == nonce) {"
    replace(REPLY, before, """        match self.shell_pointer.pending.as_ref() {
            Some(request) => eprintln!("QA request nonce={} reply={} age_ms={} epoch_matches={} origin_matches={} dimensions={:?}/{:?} allowed={}",
                request.nonce, nonce, request.created.elapsed().as_millis(),
                request.epoch == self.prompt_input_epoch, request.origin == self.origin,
                request.dimensions, (self.cols, self.rows), self.shell_pointer_allowed()),
            None => eprintln!("QA request missing nonce={nonce}"),
        }
""" + before)


def build():
    command = ["cargo", "test", "--config", ".github/ci-profile.toml", "--profile", "ci",
               "--locked", "-p", "pebrel", "--bin", "pebrel", "--features", "gpui-test-support",
               "--no-run", "--message-format=json"]
    compiled = subprocess.run(command, stdout=subprocess.PIPE, text=True)
    binary = None
    for line in compiled.stdout.splitlines():
        entry = json.loads(line)
        if (entry.get("reason") == "compiler-artifact" and entry["target"]["name"] == "pebrel"
                and entry["profile"]["test"] and entry.get("executable")):
            binary = entry["executable"]
        if entry.get("reason") == "compiler-message" and entry["message"]["level"] == "error":
            print(entry["message"].get("rendered", entry["message"]["message"]))
    compiled.check_returncode()
    if not binary:
        raise RuntimeError("cargo did not emit the Pebrel test binary")
    return binary


def run(output):
    output.mkdir(parents=True, exist_ok=True)
    result = []
    for revision, commit in REVISIONS.items():
        subprocess.run(["git", "checkout", "--detach", commit], check=True)
        instrument()
        try:
            executable = build()
            for mode in ("normal-1", "normal-2", "delayed"):
                for name, fixture in NAMES.items():
                    env = os.environ.copy()
                    if mode == "delayed":
                        env["PEBREL_QA_DELAY"] = "1"
                    run = subprocess.run([executable, fixture, "--exact", "--nocapture"], env=env,
                                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
                    (output / f"{revision}-{name}-{mode}.txt").write_text(run.stdout)
                    states = [line.strip() for line in run.stdout.splitlines() if "QA " in line]
                    result.append(dict(revision=revision, commit=commit, fixture=name, mode=mode,
                                       returncode=run.returncode, observations=states))
                    print(result[-1], flush=True)
                    if "running 1 test" not in run.stdout or not states:
                        raise RuntimeError("fixture did not produce its observation")
        finally:
            (output / "observations.json").write_text(json.dumps(result, indent=2) + "\n")
            subprocess.run(["git", "restore", "--worktree", "--", str(DRAG), str(CHORD), str(REPLY)], check=True)


if __name__ == "__main__":
    if sys.argv[1] == "--validate":
        instrument()
    else:
        run(Path(sys.argv[1]))
