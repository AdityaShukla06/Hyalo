"""Installs and removes Hyalo in a sandbox: folders under target/install-gate and a registry key of its own.

    python scripts/install_gate.py dist/hyalo.exe

Needs a build with hyaloctl packed in (scripts/package.ps1). Nothing is started that touches the taskbar, and the real
settings, PATH and coding tools are never opened for writing.
"""
import os, shutil, subprocess, sys, time, winreg

EXE = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "dist/hyalo.exe")
BASE = os.path.abspath("target/install-gate")
KEY = r"Software\HyaloInstallGate"
PATH0 = r"C:\Tools;%USERPROFILE%\bin"
RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"
GONE = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Hyalo"
bad = 0


def check(what, ok, more=""):
    global bad
    bad += not ok
    print(("ok    " if ok else "WRONG ") + what, more)


def drop(root, sub):
    try:
        with winreg.OpenKey(root, sub, 0, winreg.KEY_ALL_ACCESS) as k:
            while True:
                try:
                    drop(k, winreg.EnumKey(k, 0))
                except OSError:
                    break
        winreg.DeleteKey(root, sub)
    except FileNotFoundError:
        pass


def put(sub, name, value, kind=winreg.REG_SZ):
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, KEY + "\\" + sub) as k:
        winreg.SetValueEx(k, name, 0, kind, value)


def get(sub, name, root=KEY + "\\"):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, root + sub) as k:
            return winreg.QueryValueEx(k, name)[0]
    except FileNotFoundError:
        return None


def files(d):
    return sorted(os.path.relpath(os.path.join(p, f), d) for p, _, fs in os.walk(d) for f in fs)


real = [get(s, n, "") for s, n in [("Environment", "Path"), (RUN, "Hyalo"), (GONE, "DisplayVersion")]]
for purge in [False, True]:
    print(f"\nround with{'' if purge else 'out'} --purge")
    shutil.rmtree(BASE, ignore_errors=True)
    drop(winreg.HKEY_CURRENT_USER, KEY)
    dirs = {n: os.path.join(BASE, n) for n in ["Local", "Roaming", "tools", "download"]}
    menu = os.path.join(dirs["Roaming"], r"Microsoft\Windows\Start Menu\Programs")
    for d in [dirs["Local"], menu, os.path.join(dirs["tools"], ".claude"), dirs["download"]]:
        os.makedirs(d)
    settings = os.path.join(dirs["tools"], r".claude\settings.json")
    open(settings, "w").write('{\n  "model": "opus"\n}\n')
    exe = shutil.copy(EXE, os.path.join(dirs["download"], "hyalo.exe"))
    env = {k: v for k, v in os.environ.items() if k != "HYALO_HOME"}
    env |= {"LOCALAPPDATA": dirs["Local"], "APPDATA": dirs["Roaming"], "HYALO_TEST": "1", "HYALO_REG": KEY, "HYALO_TOOLS_HOME": dirs["tools"], "CLAUDE_CONFIG_DIR": os.path.join(dirs["tools"], ".claude")}
    run = lambda *a, e=exe: subprocess.run([e, *a], env=env, capture_output=True, text=True, timeout=60)
    put("Environment", "Path", PATH0, winreg.REG_EXPAND_SZ)
    put(r"Software\Microsoft\Windows\CurrentVersion", "x", "")
    put(RUN, "Hyalo", f'"{exe}"')

    r = run("--install")
    check("install ends well", r.returncode == 0, r.stderr)
    home = os.path.join(dirs["Local"], r"Programs\Hyalo")
    new, ctl = os.path.join(home, "hyalo.exe"), os.path.join(home, "hyaloctl.exe")
    check("both programs are there, from one file", files(home) == ["hyalo.exe", "hyaloctl.exe"], str(files(home)))
    check("hyaloctl runs", run("--version", e=ctl).stdout.startswith("hyaloctl "), run("--version", e=ctl).stdout.strip())
    check("shortcut", os.path.exists(os.path.join(menu, "Hyalo.lnk")))
    check("Installed apps", (get(GONE, "UninstallString") or "").endswith("--uninstall") and get(GONE, "DisplayVersion") is not None, get(GONE, "DisplayVersion") or "")

    # What a user would have switched on: PATH, both places; a coding tool; settings.
    kept = os.path.join(dirs["Local"], r"Hyalo\bin")
    put("Environment", "Path", f"{PATH0};{kept};{home}", winreg.REG_EXPAND_SZ)
    before = open(settings, "rb").read()
    r = run("--hooks", "connect", "claude", e=new)
    check("Claude Code connected (a copy)", r.returncode == 0 and b"hyaloctl" in open(settings, "rb").read(), r.stderr)
    data = os.path.join(dirs["Local"], "Hyalo")
    os.makedirs(kept, exist_ok=True)
    shutil.copy(ctl, kept)
    open(os.path.join(data, "todos.json"), "w").write("[]")

    r = run("--uninstall", "--quiet", *(["--purge"] if purge else []), e=new)
    check("uninstall ends well", r.returncode == 0, r.stderr)
    end = time.time() + 20
    while os.path.exists(home) and time.time() < end:
        time.sleep(0.5)
    check("programs and folder gone", not os.path.exists(home), str(files(home)) if os.path.exists(home) else "")
    check("shortcut gone", not files(dirs["Roaming"]), str(files(dirs["Roaming"])))
    check("registry as before", get(GONE, "DisplayVersion") is None and get(RUN, "Hyalo") is None)
    check("PATH as before", get("Environment", "Path") == PATH0, get("Environment", "Path"))
    check("Claude Code's settings as before", open(settings, "rb").read() == before)
    left = files(data) if os.path.exists(data) else []
    check("data", left == [] and not os.path.exists(data) if purge else "todos.json" in left and not any(f.endswith(".exe") for f in left), str(left))
    check("nothing beside the settings file", files(os.path.join(dirs["tools"], ".claude")) == ["settings.json"], str(files(os.path.join(dirs["tools"], ".claude"))))

drop(winreg.HKEY_CURRENT_USER, KEY)
check("the real registry was not touched", real == [get(s, n, "") for s, n in [("Environment", "Path"), (RUN, "Hyalo"), (GONE, "DisplayVersion")]])
shutil.rmtree(BASE, ignore_errors=True)
sys.exit(bool(bad))
