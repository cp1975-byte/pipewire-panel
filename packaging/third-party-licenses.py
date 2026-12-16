"""Prints the licence texts of the Rust libraries and fonts built into the program."""
import json
import pathlib
import subprocess

meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform",
     "x86_64-unknown-linux-gnu"],
    check=True, capture_output=True, text=True).stdout)
texts = {}
print("PipeWire Panel includes these libraries:\n")
for p in sorted(meta["packages"], key=lambda p: p["name"]):
    if p["source"] is None:
        continue
    print(f"- {p['name']} {p['version']}: {p['license'] or 'see text below'}")
    folder = pathlib.Path(p["manifest_path"]).parent
    for f in sorted(folder.rglob("*")):
        name = f.name.upper()
        font = "fonts" in f.relative_to(folder).parts[:-1] and f.suffix.lower() == ".txt"
        if f.is_file() and f.suffix != ".rs" and (font or name.startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "OFL", "UFL"))):
            text = f.read_text(errors="replace").strip()
            texts.setdefault(text, []).append(f"{p['name']} {p['version']}")
for text, users in texts.items():
    print("\n" + "=" * 78 + "\n" + ", ".join(dict.fromkeys(users)) + "\n" + "-" * 78 + "\n" + text)
