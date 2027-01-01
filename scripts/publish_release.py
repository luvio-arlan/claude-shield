#!/usr/bin/env python3
"""Finalize an attested release draft on the publisher Mac. No signing material in CI."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
import time

ROOT = Path(__file__).resolve().parents[1]
REPO = "luvio-arlan/claude-shield"
WORKFLOW = ".github/workflows/release.yml"
SIGNATURE = "SHA256SUMS.txt.sig"
FIELDS = "databaseId,tagName,isDraft,isPrerelease,name,body,assets"
LIMITS = json.loads((ROOT / "perf/budget.json").read_text())["updater"]


def version(tag):
    part = r"(?:0|[1-9][0-9]*)"
    if not re.fullmatch(rf"v{part}\.{part}\.{part}", tag) or len(tag) > 60:
        raise ValueError("Expected canonical vX.Y.Z")
    return tuple(map(int, tag[1:].split(".")))


def require_newer(tag, latest):
    if version(tag) <= version(latest):
        raise ValueError(f"Refusing to replace {latest} with {tag}")


def normalize(notes):
    return notes.replace("\r\n", "\n").strip("\n")


def validate_release(release, tag, notes, *, signed, draft, root=None):
    version(tag)
    if (release["tagName"] != tag or release["name"] != f"Claude Shield {tag}"
            or release["isDraft"] is not draft or release["isPrerelease"] is not False
            or not normalize(notes) or normalize(release["body"]) != normalize(notes)):
        raise ValueError("Unexpected release identity, state or notes")
    names = {f"Claude-Shield-{tag}-macOS-arm64.{ext}" for ext in ("dmg", "zip")} | {"SHA256SUMS.txt"}
    if signed:
        names.add(SIGNATURE)
    assets = release["assets"]
    if len(assets) != len(names) or {a["name"] for a in assets} != names:
        raise ValueError("Unexpected, missing or duplicate assets")
    for asset in assets:
        name = asset["name"]
        if (asset["state"] != "uploaded" or type(asset["size"]) is not int or asset["size"] <= 0
                or (name.endswith(".zip") and asset["size"] > LIMITS["zip_bytes"])
                or (name == SIGNATURE and asset["size"] != 64)
                or (name == "SHA256SUMS.txt" and asset["size"] > LIMITS["checksums_bytes"])
                or not re.fullmatch(r"sha256:[0-9a-f]{64}", asset.get("digest") or "")):
            raise ValueError(f"Invalid metadata for {name}")
        if root is not None:
            path = root / name
            if (path.is_symlink() or not path.is_file() or path.stat().st_size != asset["size"]
                    or "sha256:" + hashlib.sha256(path.read_bytes()).hexdigest() != asset["digest"]):
                raise ValueError(f"Downloaded or uploaded asset mismatch for {name}")


def select_build(runs, tag, commit):
    matched = []
    for path, branch, events in ((".github/workflows/ci.yml", "main", {"push"}),
                                 (WORKFLOW, tag, {"push", "workflow_dispatch"})):
        run = max((r for r in runs if r["path"] == path and r["head_sha"] == commit
                   and r["head_branch"] == branch and r["event"] in events),
                  key=lambda r: (r["id"], r["run_attempt"]), default=None)
        if run and run["status"] == "completed":
            if run["conclusion"] != "success":
                raise ValueError(f"{path} failed at https://github.com/{REPO}/actions/runs/{run['id']}")
            matched.append(run)
    return matched[-1] if len(matched) == 2 else None


def verify_evidence(proof, release, tag, build):
    # gh verifies the trust chain, workflow, source SHA, ref and runner.
    # Require one statement binding *all* downloaded files to this exact run attempt.
    expected = {a["name"]: a["digest"][7:] for a in release["assets"] if a["name"] != SIGNATURE}
    invocation = f"https://github.com/{REPO}/actions/runs/{build['id']}/attempts/{build['run_attempt']}"
    for result in proof:
        statement = result["verificationResult"]["statement"]
        predicate = statement["predicate"]
        workflow = predicate["buildDefinition"]["externalParameters"]["workflow"]
        subjects = statement["subject"]
        if (workflow["ref"] == f"refs/tags/{tag}" and workflow["path"] == WORKFLOW
                and predicate["runDetails"]["metadata"]["invocationId"] == invocation
                and len(subjects) == len(expected) == 3
                and {s["name"]: s["digest"]["sha256"] for s in subjects} == expected):
            return
    raise ValueError("No verified attestation binds all three assets to this release run")


def output(*args):
    return subprocess.check_output(args, text=True, timeout=180).strip()


def gh_json(*args):
    for attempt in range(3):
        try:
            return json.loads(output("gh", *args))
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
            if attempt == 2:
                raise
            time.sleep(3 * (attempt + 1))


def check_revision(tag):
    version(tag)
    commit = output("git", "rev-parse", "HEAD")
    if (output("git", "status", "--porcelain") or output("git", "branch", "--show-current") != "main"
            or output("git", "rev-parse", f"refs/tags/{tag}^{{commit}}") != commit
            or (ROOT / "VERSION").read_text().strip() != tag[1:]):
        raise ValueError("Expected a clean main checkout at the release tag")
    remote = f"repos/{REPO}/commits"
    if any(gh_json("api", f"{remote}/{ref}")["sha"] != commit for ref in ("main", tag)):
        raise ValueError("Remote tag or main does not match this checkout")
    return commit


def successful_build(tag, commit, wait):
    deadline = time.monotonic() + 5400
    while True:
        runs = gh_json("api", f"repos/{REPO}/actions/runs?head_sha={commit}&per_page=50")["workflow_runs"]
        build = select_build(runs, tag, commit)
        if build:
            return build
        if not wait or time.monotonic() >= deadline:
            raise ValueError("Both CI and the tagged release build must be successful")
        print(f"Waiting for CI and the release draft for {tag}…", flush=True)
        time.sleep(15)


def release(tag):
    return gh_json("release", "view", tag, "--repo", REPO, "--json", FIELDS)


def latest():
    return gh_json("api", f"repos/{REPO}/releases/latest")["tag_name"]


def publish(tag, wait):
    commit = check_revision(tag)
    require_newer(tag, latest())
    build = successful_build(tag, commit, wait)
    notes = output("python3", "scripts/gen-changelog.py", tag[1:], "--extract")
    original = release(tag)
    release_id = original["databaseId"]
    signed = any(a["name"] == SIGNATURE for a in original["assets"])
    validate_release(original, tag, notes, signed=signed, draft=True)

    def recheck(root, *, signed, draft=True):
        current = release(tag)
        if current["databaseId"] != release_id:
            raise ValueError("The release was replaced")
        validate_release(current, tag, notes, signed=signed, draft=draft, root=root)
        if draft:
            active = successful_build(tag, commit, False)
            if (check_revision(tag) != commit or active["id"] != build["id"]
                    or active["run_attempt"] != build["run_attempt"]):
                raise ValueError("Source or workflow run changed during publication")
            require_newer(tag, latest())

    with TemporaryDirectory(prefix="shield-publish-") as tmp:
        root = Path(tmp)
        patterns = [arg for a in original["assets"] for arg in ("--pattern", a["name"])]
        subprocess.run(["gh", "release", "download", tag, "--repo", REPO, "--dir", tmp, *patterns],
                       check=True, timeout=300)
        validate_release(original, tag, notes, signed=signed, draft=True, root=root)
        for asset in original["assets"]:
            if asset["name"] != SIGNATURE:
                proof = gh_json("attestation", "verify", str(root / asset["name"]), "--repo", REPO,
                                "--source-ref", f"refs/tags/{tag}", "--source-digest", commit,
                                "--signer-workflow", f"{REPO}/{WORKFLOW}",
                                "--deny-self-hosted-runners", "--format", "json")
                verify_evidence(proof, original, tag, build)
                print("Verified provenance for", asset["name"], flush=True)
        subprocess.run(["./scripts/verify-release.sh", tmp, "--static"], check=True)
        recheck(root, signed=signed)
        if not signed:
            subprocess.run(["./scripts/update-signature.sh", "sign", tmp], check=True)
        subprocess.run(["./scripts/update-signature.sh", "verify", tmp], check=True)
        subprocess.run(["./scripts/test-signed-update.sh", tmp], check=True)
        if not signed:
            subprocess.run(["gh", "release", "upload", tag, str(root / SIGNATURE), "--repo", REPO],
                           check=True, timeout=180)
        recheck(root, signed=True)
        subprocess.run(["gh", "api", "--method", "PATCH", f"repos/{REPO}/releases/{release_id}",
                        "-F", "draft=false", "-f", "make_latest=true", "--silent"], check=True, timeout=180)
        recheck(root, signed=True, draft=False)
        if latest() != tag:
            raise ValueError("Published release has not become latest")
    print(f"Published and verified https://github.com/{REPO}/releases/tag/{tag}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("--wait", action="store_true")
    parser.add_argument("--preflight", action="store_true")
    options = parser.parse_args()
    os.chdir(ROOT)
    os.umask(0o077)
    os.environ["GH_HOST"] = "github.com"
    try:
        if options.preflight:
            require_newer(options.tag, latest())
        else:
            publish(options.tag, options.wait)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as exc:
        sys.exit(f"Publication stopped. Inspect the release before resuming. {exc}")
