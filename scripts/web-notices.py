"""Collect the license texts of the locked WebAssembly dependency tree."""
import json
from pathlib import Path
import subprocess

target = "wasm32-unknown-unknown"


def cargo(command, *args):
    return subprocess.check_output(["cargo", command, "--locked", *args], text=True)


metadata = json.loads(cargo("metadata", "--format-version=1", "--filter-platform", target,
                            "--manifest-path", "Cargo.toml"))
packages = {(p["name"], p["version"]): p for p in metadata["packages"]}
tree = cargo("tree", "--target", target, "-p", "nihime", "-e", "normal",
             "--prefix", "none", "--format", "{p}")
used = {(name, version.removeprefix("v")) for name, version, *_ in
        (line.split() for line in tree.splitlines()) if name != "nihime"}
texts = {}
print("Nihime Web — third-party notices\n")
print("Bundled fonts: OFL.txt, bizudpmincho-OFL.txt, gothica1-OFL.txt, gowunbatang-OFL.txt\n")
for name, version in sorted(used):
    package = packages[name, version]
    root = Path(package["manifest_path"]).parent
    files = sorted(f for f in root.iterdir() if f.is_file() and
                   f.name.lower().startswith(("license", "licence", "copying", "notice")))
    if not files:
        # Some subcrates ship without their project's root license files.
        if name.startswith("iced_"):
            sibling = "iced"
        elif name in ("zune-core", "zune-jpeg"):
            sibling = name
        else:
            raise SystemExit(f"Missing license for {name} {version}")
        for key in sorted(used):
            if key[0] == sibling:
                files = sorted(Path(packages[key]["manifest_path"]).parent.glob("LICENSE*"))
                if files:
                    break
    if not files:
        raise SystemExit(f"No project license for {name} {version}")
    refs = [texts.setdefault(f.read_text(encoding="utf-8").strip(), len(texts) + 1) for f in files]
    print(name, version, package["license"], ", ".join(f"[{i}]" for i in refs))
for text, index in texts.items():
    print(f"\n[{index}]\n{text}")
