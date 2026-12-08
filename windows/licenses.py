"""Collects the license texts of all Rust libraries in the program.

Usage: licenses.py TARGET OUTPUT_DIR

Fails if a library comes without one, so that none is forgotten when the
dependencies change. Prints all their licenses as one SPDX expression, for
the .deb and .rpm packages.
"""

import json
import pathlib
import re
import shutil
import subprocess
import sys

NAMES = re.compile(r"(licen[sc]e|copying|copyright|notice|unlicense)", re.IGNORECASE)


def cargo(*args):
    return subprocess.run(["cargo", *args], check=True, stdout=subprocess.PIPE, text=True).stdout


def main():
    target, out = sys.argv[1], pathlib.Path(sys.argv[2])
    metadata = json.loads(cargo("metadata", "--locked", "--format-version=1"))
    packages = {(p["name"], p["version"]): p for p in metadata["packages"]}

    # Only what ends up in the program: no build tools, macros or test helpers.
    tree = cargo("tree", "--locked", "--target", target, "--edges", "normal,no-proc-macro",
                 "--prefix", "none", "--format", "{p}")
    used = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}

    missing = []
    expressions = set()
    for name, version in sorted(used):
        package = packages[name, version.removeprefix("v")]
        if package["source"] is None:
            expressions.add(spdx(package["license"]))
            continue  # gitkrab itself, whose LICENSE is copied separately
        folder = pathlib.Path(package["manifest_path"]).parent
        texts = [path for path in folder.iterdir() if NAMES.match(path.name)]
        if not texts:
            missing.append(f"{name} {version} ({package['license']})")
            continue
        expressions.add(spdx(package["license"]))
        destination = out / f"{name}-{package['version']}"
        destination.mkdir(parents=True)
        (destination / "INFO.txt").write_text(
            f"License: {package['license']}\nSource: {package['repository']}\n"
        )
        for path in texts:
            if path.is_dir():
                shutil.copytree(path, destination / path.name)
            else:
                shutil.copy(path, destination)
    if missing:
        sys.exit("No license text found for:\n" + "\n".join(missing))
    print(" AND ".join(sorted(expressions)))


def spdx(license):
    """Turns e.g. "MIT/Apache-2.0" into "(Apache-2.0 OR MIT)"."""
    choices = sorted(set(re.split(r"\s*/\s*|\s+OR\s+", license.strip())))
    return choices[0] if len(choices) == 1 else "(" + " OR ".join(choices) + ")"


main()
