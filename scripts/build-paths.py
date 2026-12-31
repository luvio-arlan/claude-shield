"""Keep build-machine paths out of Rust file!() strings and shipped executables."""

import os
from pathlib import Path
import re
import sys


def mappings(root):
    home = os.environ["HOME"]
    paths = {}
    for source, label in (
        (home, "home"),
        (root, "claude-shield"),
        (os.environ.get("CARGO_HOME") or os.path.join(home, ".cargo"), "cargo"),
        (os.environ.get("RUSTUP_HOME") or os.path.join(home, ".rustup"), "rustup"),
    ):
        # Some macros preserve the caller's spelling (including repeated separators).
        for path in (source.rstrip("/"), os.path.abspath(source), os.path.realpath(source)):
            if os.path.isabs(path) and path != "/":
                paths[path] = f"/build/{label}"
    return paths


def rustflags(paths):
    # Cargo prefers encoded flags. Use its separator to preserve spaces in path arguments.
    sep = "\x1f"
    if "CARGO_ENCODED_RUSTFLAGS" in os.environ:
        flags = os.environ["CARGO_ENCODED_RUSTFLAGS"].split(sep)
    else:
        flags = os.environ.get("RUSTFLAGS", "").split()
    # rustc uses the last matching prefix. Put nested directories after their parents.
    for path in sorted(paths, key=len):
        if sep in path:
            sys.exit("Unsupported separator in build directory")
        flags.append(f"--remap-path-prefix={path}={paths[path]}")
    return sep.join(filter(None, flags))


def verify(paths, binaries):
    prefixes = [os.fsencode(path + "/") for path in paths]
    # Rechecking downloaded packages runs under a different account than the builder.
    external = re.compile(rb"/Users/(?:runner/|[^/\x00\r\n]{1,255}/\.(?:cargo|rustup)/)")
    for binary in binaries:
        data = Path(binary).read_bytes()
        if any(prefix in data for prefix in prefixes) or external.search(data):
            sys.exit(f"Build directory embedded in {Path(binary).name}. Refusing package.")


if __name__ == "__main__":
    mode, root, *files = sys.argv[1:]
    if mode == "flags" and not files:
        print(rustflags(mappings(root)), end="")
    elif mode == "verify" and files:
        verify(mappings(root), files)
    else:
        sys.exit("Expected flags ROOT or verify ROOT FILE...")
