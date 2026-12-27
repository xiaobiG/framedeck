"""Pinned arm64 build inputs for the local player. No global installs."""
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


QT = {
    "qtbase": "c4dfc40f1be702eaa08e08cf87a749c44c55e5eb09e46a7933f18ab4b7ca7ac7",
    "qtdeclarative": "9b499244b4feafc9d5ff7cdb2ed8baf8ddbb7e71f6cd828c57707e37c8327beb",
    "qtsvg": "14f0e28662ba3d2d6b297916746e5b45197cf5cca408de7c5249ce628aecdd02",
}
RUST = {
    "rustc": "363255fc6383e76914f449499d3262fffa7cedbd1f3141f43a042656372ed1f4",
    "rust-std": "7122678529507c84881fe191fa2be6d28014b9cbf73723853d161680bffe2b0d",
    "cargo": "b0605e3bfa84d23e6566f91c8b7451b75f45ea20bb43ebb86c646c48ddfc6d37",
    "clippy": "470a4a7607e5880a74437dd78e4465f3e55d59cdad76338abe6839dbe965e81e",
    "rustfmt": "463ea8a5ee29ccdf249113ee369fec2cf8954333cfec1244e7f352cfea20e011",
}
SOURCES = {
    "KDE/mpvqt": "8a4d1ae9d1a1c5c94cd96bccb5330b83c1704b99",
    "mpv-player/mpv": "afd386480c27e8556e9fdef503a9ca82ab754d4f",
    "haasn/libplacebo": "275f7dea27924cdd34ab2e6c20e448b6bc4fab65",
    "libass/libass": "4a05d8127f525943ebf45fdc6497c9e665947f0d",
    "fribidi/fribidi": "68162babff4f39c4e2dc164a5e825af93bda9983",
    "KDAB/cxx-qt-cmake": "06a121ef560a0b368008ca3de35fb185fe91de21",
    "corrosion-rs/corrosion": "a1a1aaa057a5da656c06c3d8505b767a4e941709",
}


def run(*args, **kwargs):
    subprocess.run(args, check=True, **kwargs)


def download(path, url, sha):
    candidate = path
    if not path.exists():
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as out:
            candidate = Path(out.name)
        run("curl", "-fLsS", "--retry", "3", "--connect-timeout", "15", url, "-o", candidate)
    digest = hashlib.sha256()
    with candidate.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    if digest.hexdigest() != sha:
        raise SystemExit(f"Checksum mismatch for {candidate}. Check the cached archive and source.")
    if candidate != path:
        candidate.rename(path)
    return path


def source(path, repo, revision):
    if not (path / ".git").exists():
        run("git", "init", "-q", path)
        run("git", "fetch", "--depth", "1", f"https://github.com/{repo}.git", revision, cwd=path)
        run("git", "checkout", "--detach", "FETCH_HEAD", cwd=path)
    current = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=path, text=True).strip()
    if current != revision:
        raise SystemExit(f"Unexpected {repo} revision. Expected {revision}, found {current}.")


def prepare(d, flags):
    src, archives, prefix = d / "src", d / "archives", d / "prefix"
    for path in (src, archives, prefix):
        path.mkdir(parents=True, exist_ok=True)
    for tool in ("7zz", "cmake", "ninja", "meson", "git", "pkg-config", "ffmpeg", "ffprobe"):
        if not shutil.which(tool):
            raise SystemExit(f"Missing build prerequisite: {tool}")
    run("pkg-config", "--exists", "--print-errors", "libavcodec", "libavformat", "libavutil",
        "libavfilter", "libswscale", "libswresample", "harfbuzz", "freetype2")

    manifest = prefix / "lib/rustlib/components"
    installed = manifest.read_text().splitlines() if manifest.exists() else []
    for name, sha in RUST.items():
        component = {"rust-std": "rust-std-aarch64-apple-darwin", "clippy": "clippy-preview",
                     "rustfmt": "rustfmt-preview"}.get(name, name)
        if component in installed:
            continue
        stem = f"{name}-1.101.0-aarch64-apple-darwin"
        url = f"https://static.rust-lang.org/dist/2026-12-24/{stem}.tar.xz"
        archive = download(archives / (stem + ".tar.xz"), url, sha)
        run("tar", "xf", archive, "-C", src)
        run(src / stem / "install.sh", f"--prefix={prefix}", "--disable-ldconfig")
    run("cargo", "fetch", "--locked", "--target", "aarch64-apple-darwin", cwd=d.parents[1])
    for name, sha in QT.items():
        url = ("https://download.qt.io/online/qtsdkrepository/mac_x64/desktop/qt6_683/"
               f"qt6_683/qt.qt6.683.clang_64/6.8.3-0-202503201723{name}"
               "-MacOS-MacOS_14-Clang-MacOS-MacOS_14-X86_64-ARM64.7z")
        archive = download(archives / (name + ".7z"), url, sha)
        run("7zz", "x", "-aos", "-xr!*.dSYM", f"-o{d}/Qt", archive)
    ecm = "extra-cmake-modules-6.15.0.tar.xz"
    archive = download(archives / ecm, "https://download.kde.org/stable/frameworks/6.15/" + ecm,
                       "f7cd022095a9e6bdbe5897720a24bfda81d211757b7c08b173061962bf2ee0b2")
    if not (prefix / "share/ECM/cmake/ECMConfig.cmake").exists():
        run("tar", "xf", archive, "-C", src)
        run("cmake", "-G", "Ninja", "-S", src / "extra-cmake-modules-6.15.0", "-B", d / "ecm-build",
            f"-DCMAKE_INSTALL_PREFIX={prefix}", "-DBUILD_TESTING=OFF", "-DBUILD_DOC=OFF")
        run("cmake", "--install", d / "ecm-build")
    for repo, rev in SOURCES.items():
        source(src / repo.split("/")[1], repo, rev)
    for repo in ["Dav1dde/glad", "fastfloat/fast_float", "pallets/jinja", "pallets/markupsafe",
                 "KhronosGroup/Vulkan-Headers"]:
        local = "3rdparty/" + repo.split("/")[1]
        rev = subprocess.check_output(["git", "rev-parse", "HEAD:" + local],
                                      cwd=src / "libplacebo", text=True).strip()
        source(src / "libplacebo" / local, repo, rev)
    build_libraries(d, flags)


def build_libraries(d, flags):
    src, prefix = d / "src", d / "prefix"
    # Even the OpenGL-only build compiles libplacebo's Vulkan stubs.
    env = dict(os.environ, CPATH=str(src / "libplacebo/3rdparty/Vulkan-Headers/include"))
    for name, build, options in (
        ("fribidi", "fribidi-build", ["-Ddocs=false", "-Dbin=false", "-Dtests=false"]),
        ("libass", "libass-build", ["-Dfontconfig=disabled", "-Dcoretext=enabled",
                                    "-Dlibunibreak=disabled"]),
        ("libplacebo", "pla-build", ["-Dopengl=enabled", "-Dvulkan=disabled", "-Dshaderc=disabled",
                                     "-Dglslang=disabled", "-Ddemos=false"]),
        ("mpv", "mpv-build", ["-Dcplayer=false", "-Dlibmpv=true", "-Dauto_features=disabled",
                              "-Diconv=enabled", "-Dcocoa=enabled", "-Dcoreaudio=enabled",
                              "-Dgl=enabled", "-Dgl-cocoa=enabled", "-Dvideotoolbox-gl=enabled",
                              "-Dswift-build=enabled", "-Dmacos-cocoa-cb=disabled"]),
    ):
        run("meson", "setup", d / build, src / name, "--prefix", prefix, "--buildtype", "release",
            "--wrap-mode=nodownload", *options, env=env)
        run("meson", "install", "-C", d / build, env=env)

    # Patch an exported snapshot only. Keep the upstream checkout intact.
    local = src / "mpvqt-local"
    if not local.exists():
        snapshot = d / "mpvqt.tar"
        run("git", "archive", "-o", snapshot, "HEAD", cwd=src / "mpvqt")
        local.mkdir()
        run("tar", "xf", snapshot, "-C", local)
        controller = local / "src/mpvcontroller.cpp"
        text, count = re.subn(
            r'(?ms)^    QString configPath = QStandardPaths::writableLocation.+?'
            r'setProperty\(QStringLiteral\("include"\), configPath\);',
            "    // FrameDeck: ignore host settings in standalone builds.", controller.read_text())
        if count != 1:
            raise SystemExit("Unexpected MpvQt configuration code")
        controller.write_text(text)
        # ECM 6.15's optional formatter target violates CMake 4's CMP0175.
        cmake = local / "CMakeLists.txt"
        cmake.write_text(cmake.read_text().replace("    kde_clang_format(${ALL_CLANG_FORMAT_SOURCE_FILES})\n", ""))
    if "mpvqt.conf" in (local / "src/mpvcontroller.cpp").read_text():
        raise SystemExit("MpvQt must ignore host configuration")
    run("cmake", "-S", local, "-B", d / "mpvqt-build", *flags, f"-DCMAKE_INSTALL_PREFIX={prefix}",
        "-DBUILD_TESTING=OFF", "-DCMAKE_CXX_SCAN_FOR_MODULES=OFF",
        "-DCMAKE_CXX_FLAGS=-DQ_STATIC_LOGGING_CATEGORY=Q_LOGGING_CATEGORY")
    run("cmake", "--build", d / "mpvqt-build", "--target", "install", "-j", "4")
