# Runs the examples of docs/tiles.md against a running test copy of Hyalo (same HYALO_HOME, so the same pipe).
import json, os, shutil, subprocess, sys, tempfile, time

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BIN = ROOT + r"\target\fast"
env = dict(os.environ, PATH=BIN + os.pathsep + os.environ["PATH"], HYALO_HOME=ROOT + r"\target\tiles-home")
ok = True


def show(name, p, want):
    global ok
    good = p.returncode == want
    ok &= good
    said = [l for l in (p.stderr or "").splitlines() if l.startswith("hyaloctl:")]
    print(f"{name}: exit {p.returncode} (want {want}); {said[-1] if said else 'no tile'} -> {'ok' if good else 'WRONG'}")


# PowerShell: the function from the page, with 2 s instead of 20 so the check is quick.
fn = "function long { hyaloctl run --title ($args -join ' ') --after 2 -- @args; }"
for cmd, want in [("long cmd /c exit 4", 4), ("long ping -n 4 127.0.0.1", 0), ("long cmd /c 'ping -n 4 127.0.0.1 >nul & exit 6'", 6)]:
    p = subprocess.run(["powershell", "-NoProfile", "-Command", f"{fn}; {cmd} | Out-Null; exit $LASTEXITCODE"], capture_output=True, text=True, env=env)
    show(f"PowerShell `{cmd}`", p, want)

# git: a pre-push hook that runs the tests; one failing, one passing.
tmp = tempfile.mkdtemp()
bare, work = os.path.join(tmp, "remote.git"), os.path.join(tmp, "work")
g = lambda *a, cwd=work: subprocess.run(["git", *a], cwd=cwd, capture_output=True, text=True, env=env)
subprocess.run(["git", "init", "--bare", "-q", bare], env=env)
subprocess.run(["git", "clone", "-q", bare, work], env=env, capture_output=True)
open(os.path.join(work, "a.txt"), "w").write("a")
g("add", "."); g("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "a")
hook = os.path.join(work, ".git", "hooks", "pre-push")
for test, want in [("import sys; sys.exit(1)", 1), ("print('all tests passed')", 0)]:
    open(hook, "w", newline="\n").write(f'#!/bin/sh\nexec hyaloctl run --title "Tests before push" -- python -c "{test}"\n')
    p = g("push", "-q", "origin", "HEAD")
    show(f"git pre-push with tests {'failing' if want else 'passing'}", p, 0 if want == 0 else 1)
shutil.rmtree(tmp, ignore_errors=True)

# npm: a script run through hyaloctl, found as npm.cmd.
tmp = tempfile.mkdtemp()
json.dump({"name": "x", "version": "1.0.0", "scripts": {"build": "node -e \"setTimeout(() => {}, 800)\"", "fails": "node -e \"process.exit(2)\""}}, open(os.path.join(tmp, "package.json"), "w"))
for script, want in [("build", 0), ("fails", 2)]:
    p = subprocess.run([BIN + r"\hyaloctl.exe", "run", "--title", f"npm run {script}", "--", "npm", "run", "--silent", script], cwd=tmp, capture_output=True, text=True, env=env)
    show(f"npm run {script}", p, want)
shutil.rmtree(tmp, ignore_errors=True)

# Python: the training loop from the page, with a pretend training step.
loop = r'''
import random, subprocess, time
def tile(*args):
    subprocess.run(["hyaloctl", *args], check=False)
def train_step():
    time.sleep(0.004)
    return random.random()
epochs, steps = 3, 200
for epoch in range(epochs):
    for step in range(steps):
        loss = train_step()
        if step % 50 == 0:
            done = (epoch + step / steps) / epochs
            tile("push", "--id", "train", "--title", "Training", "--progress", f"{done:.3f}",
                 "--detail", f"Epoch {epoch + 1} of {epochs} · loss {loss:.3f}")
tile("done", "--id", "train", "--status", "ok")
'''
t = time.perf_counter()
p = subprocess.run([sys.executable, "-c", loop], capture_output=True, text=True, env=env)
show(f"Python training loop ({(time.perf_counter() - t):.1f} s, 13 messages)", p, 0)
print("ALL OK" if ok else "SOMETHING WRONG")
