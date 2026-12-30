"""Tries the updater from end to end against a server on this PC.

    python scripts/update_gate.py            builds what is missing (a few minutes), then tries every case
    python scripts/update_gate.py --tries    only the cases

The builds are made from a copy of the sources in target/update-gate with another version number and the address of the
server built in. Every case is a trial copy with a folder of its own, so the taskbar and the user's Hyalo stay alone.
"""
import hashlib, http.server, json, os, re, shutil, subprocess, sys, threading, time

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
BASE = os.path.join(ROOT, "target", "update-gate")
PORT, REPO = 8765, "AdityaShukla06/Hyalo"
SITE = f"http://127.0.0.1:{PORT}"
OWN, NEXT = "90.0.0", "90.1.0"


def build(version):
    src = os.path.join(BASE, "src-" + version)
    for f in subprocess.check_output(["git", "ls-files", "-co", "--exclude-standard"], cwd=ROOT, text=True).splitlines():
        a, b = os.path.join(ROOT, f), os.path.join(src, f)
        if os.path.isfile(a) and not (os.path.isfile(b) and os.path.getmtime(b) == os.path.getmtime(a)):
            os.makedirs(os.path.dirname(b), exist_ok=True)
            shutil.copy2(a, b)
    toml = os.path.join(src, "Cargo.toml")
    t = open(toml, encoding="utf8").read()
    open(toml, "w", encoding="utf8", newline="\n").write(re.sub(r'(?m)^version = ".+"', f'version = "{version}"', t, count=1))
    env = dict(os.environ, HYALO_TEST_SERVER=SITE, CARGO_TARGET_DIR=os.path.join(BASE, "target-" + version))
    out = os.path.join(env["CARGO_TARGET_DIR"], "fast")
    log = open(os.path.join(BASE, version + ".log"), "w")
    for crate in ["smooth-ctl", "smooth-shell"]:
        subprocess.run(["cargo", "build", "-j", "12", "--profile", "fast", "-p", crate], cwd=src, env=env, check=True, stdout=log, stderr=log)
        env["HYALO_CTL"] = os.path.join(out, "hyaloctl.exe")
    for n in ["hyalo", "hyaloctl"]:
        shutil.copy(os.path.join(out, n + ".exe"), os.path.join(BASE, f"{n}-{version}.exe"))


def dud():
    """Says its version like a good one, and ends badly when it is started."""
    rs = os.path.join(BASE, "dud.rs")
    open(rs, "w").write('fn main() { if std::env::args().nth(1).as_deref() == Some("--version") { println!("Hyalo %s") } else { std::process::exit(3) } }' % NEXT)
    subprocess.run(["rustc", "-O", "-o", os.path.join(BASE, "dud.exe"), rs], check=True)


class Server(http.server.BaseHTTPRequestHandler):
    log_message = lambda *a: None

    def do_GET(self):
        case, answer = self.server.case, None
        name = f"/{REPO}/releases/download/v{NEXT}/hyalo.exe"
        if self.path == f"/repos/{REPO}/releases/latest" and case["kind"] != "no release":
            b = case["bytes"]
            sha = hashlib.sha256(b).hexdigest()
            sha = sha[::-1] if case["kind"] == "wrong sum" else sha
            answer = json.dumps({"tag_name": "v" + NEXT, "html_url": f"{SITE}/{REPO}/releases/tag/v{NEXT}", "body": "## New\n- A test", "assets": [
                {"name": "hyalo.exe", "size": len(b), "digest": "sha256:" + sha, "browser_download_url": SITE + name}]}).encode()
        elif self.path == name:
            case["fetched"] = True
            answer = case["bytes"]
        if answer is None:
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-Length", str(len(answer)))
        self.end_headers()
        self.wfile.write(answer[: len(answer) // 2] if case["kind"] == "broken download" and self.path == name else answer)


def says(exe):
    return subprocess.run([exe, "--version"], capture_output=True, text=True).stdout.strip()


def pids(exe):
    q = f"Get-CimInstance Win32_Process -Filter \"Name like 'hyalo%'\" | Where-Object ExecutablePath -like '{os.path.dirname(exe)}*' | ForEach-Object ProcessId"
    return [int(p) for p in subprocess.run(["powershell", "-NoProfile", "-Command", q], capture_output=True, text=True).stdout.split()]


def attempt(kind, file, expect):
    home = os.path.join(BASE, "case-" + kind.replace(" ", "-"))
    shutil.rmtree(home, ignore_errors=True)
    os.makedirs(os.path.join(home, "data"))
    exe, ctl = os.path.join(home, "hyalo.exe"), os.path.join(home, "hyaloctl.exe")
    shutil.copy(os.path.join(BASE, f"hyalo-{OWN}.exe"), exe)
    shutil.copy(os.path.join(BASE, f"hyaloctl-{OWN}.exe"), ctl)
    server.case = case = {"kind": kind, "bytes": open(os.path.join(BASE, file), "rb").read()}
    env = dict(os.environ, HYALO_HOME=os.path.join(home, "data"), HYALO_TEST="1", HYALO_TOOLS_HOME=os.path.join(home, "tools"))
    memory = lambda: json.load(open(os.path.join(home, "data", "update.json")))
    done = {
        "updated": lambda: memory()["ran"] == NEXT,
        "taken back": lambda: memory()["told"] == NEXT and memory()["ran"] == OWN and os.path.exists(exe[:-4] + ".new.exe"),
        "stays": lambda: case.get("fetched") or kind == "no release",
    }[expect]
    subprocess.Popen([exe, "--try"], env=env)
    end = time.time() + 45
    while time.time() < end:
        try:
            if done():
                break
        except (OSError, ValueError, KeyError):
            pass
        time.sleep(0.3)
    time.sleep(4)
    if expect == "updated":
        end = time.time() + 50  # it goes 40 s after the start
        while time.time() < end and os.path.exists(exe[:-4] + ".old.exe"):
            time.sleep(0.5)
    want = NEXT if expect == "updated" else OWN
    alive = pids(exe)
    seen = {"hyalo": says(exe), "hyaloctl": says(ctl), "running": len(alive), "beside": sorted(f for f in os.listdir(home) if f.endswith(".exe") and f not in ("hyalo.exe", "hyaloctl.exe"))}
    subprocess.run([exe, "--quit"], env=env, timeout=30)
    ok = seen["hyalo"] == f"Hyalo {want}" and seen["hyaloctl"] == f"hyaloctl {want}" and alive and (kind == "no release" or case.get("fetched"))
    ok = ok and (expect == "taken back" or not seen["beside"])
    print("ok   " if ok else "WRONG", f"{kind}: {expect}", seen, flush=True)
    return bool(ok)


if __name__ == "__main__":
    os.makedirs(BASE, exist_ok=True)
    if "--tries" not in sys.argv:
        ts = [threading.Thread(target=build, args=(v,)) for v in (OWN, NEXT)]
        [t.start() for t in ts]
        [t.join() for t in ts]
        dud()
    server = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Server)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    new = f"hyalo-{NEXT}.exe"
    good = [attempt("no release", new, "stays"), attempt("broken download", new, "stays"), attempt("wrong sum", new, "stays"),
            attempt("does not start", "dud.exe", "taken back"), attempt("new version", new, "updated")]
    sys.exit(not all(good))
