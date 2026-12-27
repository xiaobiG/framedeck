"""Check the staged source tree, documentation and QA references without printing private data."""
import ast
import hashlib
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)


def read(path):
    return (ROOT / path).read_text(encoding="utf-8-sig")


def check(condition, reason):
    if not condition:
        raise SystemExit(reason)


def rows(doc):
    for line in read("docs/" + doc + ".md").splitlines():
        if line.startswith("| "):
            yield [s.strip() for s in line.strip("|").split("|")]


def check_sources(paths):
    allowed = re.compile(r"^(?:app/|core/|bridge/|tests/|scripts/|docs/|packaging/|\.github/|"
                         r"(?:README\.md|LICENSE|CONTRIBUTING\.md|CHANGELOG\.md|SECURITY\.md|"
                         r"\.gitattributes|\.gitignore|Cargo\.(?:toml|lock)|CMakeLists\.txt)$)")
    private = re.compile(r"(?i)(?:[a-z]:[/\\]+users[/\\]|/(?:home|Users)/[^/ \n]+/|"
                         r"-----BEGIN (?:[A-Z0-9]+ )?PRIVATE KEY-----|"
                         r"(?:gh[pousr]_|github_pat_)[0-9A-Za-z_]{30,}|"
                         r"[\w.+-]+@[\w-]+\.[a-z]{2,}\b)")
    for path in sorted(paths):
        p = ROOT / path
        check(allowed.match(path) and p.is_file() and not p.is_symlink(), "Unexpected tracked path")
        check(not re.search(r"(?i)(?:^|/)(?:Data|Clips|\.deps|\.env|build|out|target)(?:/|$)", path),
              "Generated or private directory in index")
        if path == "docs/images/macos.png":
            # Only the reviewed, in-app demo capture is exempt from UTF-8 checks.
            check(hashlib.sha256(p.read_bytes()).hexdigest() ==
                  "5e7b0b3c84ecaa582899d5b1ce9a0a14b9f70fdfdead0d3b190fcbc2b141eaed",
                  "Review the demo capture and PNG metadata before replacing it")
            continue
        check(path == "app/previews.mm" or p.suffix.lower() in {".cpp", ".h", ".in", ".rs", ".ps1", ".qml", ".py", ".toml",
                                   ".txt", ".md", ".yml", ".lock", ""}, "Review unexpected file type")
        content = read(path)
        check("\0" not in content and not private.search(content), f"Review possible private data in {path}")
        if p.suffix == ".py":
            ast.parse(content, filename=path)
        if p.suffix == ".md":
            for link in re.findall(r"\]\(([^)]+)\)", content):
                if not link.startswith(("https://", "#")):
                    dest = (p.parent / link.split("#", 1)[0]).resolve()
                    check(dest.is_relative_to(ROOT) and
                          (dest.relative_to(ROOT).as_posix() in paths or dest.is_dir()),
                          f"Missing relative link in {path}")


def check_matrix():
    modules = set()
    impact = set()
    for row in rows("qa-matrix"):
        m = re.fullmatch(r"\[([A-Z]+)\]\(qa-cases.md#([a-z]+)\)", row[0])
        if m:
            key = m[1]
            check(key not in modules and m[2] == key.lower() and len(row) == 6, "Invalid module " + key)
            modules.add(key)
            impact.update(row[-1].split(", "))
    check(modules and not impact - modules, "Missing or unknown module")
    evidence = set()
    rust = set()
    for row in rows("qa-evidence"):
        key = row[0]
        if not re.fullmatch("[RUZV][0-9]+", key):
            continue
        check(len(row) == 4 and key not in evidence, "Duplicate or invalid reference " + key)
        if key.startswith("R"):
            path = row[2].split("]")[0].strip("[")
            name = row[3].strip(chr(96))
            check("fn " + name + "(" in read(path), "Missing Rust test " + key)
            rust.add((path, name))
        evidence.add(key)
    tests = {(f.relative_to(ROOT).as_posix(), test) for f in (ROOT / "core").rglob("*.rs")
             for test in re.findall(r"#\[test\]\s*(?:#\[ignore.*?\]\s*)?fn (\w+)\(",
                                    f.read_text(encoding="utf-8"))}
    check(tests == rust, "Rust test inventory changed. Update docs/qa-evidence.md")
    ids, linked, extensions = set(), set(), set()
    for row in rows("qa-cases"):
        key = row[0]
        if key in {"用例", "---"}:
            continue
        check(len(row) == 7 and re.fullmatch("[A-Z]+-[0-9]{2,}", key)
              and key not in ids and row[1] in {"P0", "P1", "P2"}, "Invalid case " + key)
        check(row[5] in {"已通过", "待实测"} and (row[5] == "待实测") == (row[6] == "-"),
              "Evidence and baseline disagree for " + key)
        if row[6] != "-":
            linked.update(row[6].split())
        if key.startswith("FMT-"):
            extensions.add(row[2].split()[0].lower())
        ids.add(key)
    types = read("core/src/library.rs").split("const TYPES:", 1)[1].split("];", 1)[0]
    check(set(re.findall(r'"([a-z0-9]+)"', types)) == extensions, "Update input format matrix")
    check(modules == {k.split("-")[0] for k in ids}, "Case prefixes and module IDs disagree")
    check(linked == evidence, "Unknown or unused evidence")
    smoke_line = next(line for line in read("docs/qa-matrix.md").splitlines() if line.startswith("| 日常点检 |"))
    smoke = set(re.findall(r"\b[A-Z]+-[0-9]{2,}\b", smoke_line))
    check(smoke and smoke <= ids, "Unknown case in smoke checklist")
    print(f"QA: {len(modules)} modules, {len(ids)} cases, {len(rust)} Rust tests, {len(extensions)} extensions")


if __name__ == "__main__":
    check_sources(set(git("ls-files", "-z").decode().strip("\0").split("\0")))
    version = re.search(r"project\(FrameDeck VERSION (\d+\.\d+\.\d+) ", read("CMakeLists.txt"))
    check(version and any(line.startswith("## " + version[1] + " ")
                          for line in read("CHANGELOG.md").splitlines()), "Missing changelog entry")
    check_matrix()
