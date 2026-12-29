# /// script
# requires-python = ">=3.10"
# dependencies = ["cmake==3.31.10", "ninja==1.13.2"]
# ///
"""Build the compact Windows x64 distribution from an MSVC developer shell."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target" / "windows-lean"
TARGET = "x86_64-pc-windows-msvc"
LIBS = ("cfltk", "fltk", "fltk_images", "fltk_png", "fltk_jpeg", "fltk_z")
FLAGS = "/O1 /Ob1 /DNDEBUG /Gy /Gw /GF /Zc:inline /utf-8"


def run(*args, **kwargs):
    subprocess.run(args, cwd=ROOT, check=True, **kwargs)


def native_libraries(jobs):
    # Use precisely the source Cargo resolved, not a second download of FLTK.
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--format-version", "1", "--locked",
        "--filter-platform", TARGET,
    ], cwd=ROOT))
    (package,) = [p for p in metadata["packages"] if p["name"] == "fltk-sys"]
    original = Path(package["manifest_path"]).parent / "cfltk"
    # Never patch Cargo's shared registry. A new toolchain or recipe gets a new CMake tree.
    key = hashlib.sha256(Path(__file__).read_bytes())
    for item in (package["id"], original, ROOT, shutil.which("cl"),
                 os.getenv("WindowsSDKVersion"), shutil.which("cmake"), shutil.which("ninja")):
        key.update(str(item).encode())
    work = OUT / key.hexdigest()[:12]
    work.mkdir(parents=True, exist_ok=True)
    source = work / "src"
    if not source.exists():
        with tempfile.TemporaryDirectory(dir=work) as tmp:
            copy = Path(tmp) / "src"
            shutil.copytree(original, copy, ignore=shutil.ignore_patterns(".git"))
            run("git", "apply", "--no-index",
                "--directory=" + (copy / "fltk").relative_to(ROOT).as_posix(),
                copy / "fltk.patch")
            copy.rename(source)

    build = work / "build"
    prefix = work / "install"
    run("cmake", "-S", source, "-B", build, "-G", "Ninja",
        "-DCMAKE_BUILD_TYPE=MinSizeRel", f"-DCMAKE_INSTALL_PREFIX={prefix}",
        "-DCMAKE_INSTALL_LIBDIR=lib", "-DCMAKE_INSTALL_MESSAGE=LAZY", "-DCFLTK_CARGO_BUILD=ON",
        f"-DCMAKE_C_FLAGS_MINSIZEREL={FLAGS}", f"-DCMAKE_CXX_FLAGS_MINSIZEREL={FLAGS}",
        "-DFLTK_BUILD_GL=OFF", "-DFLTK_BUILD_FORMS=OFF", "-DFLTK_BUILD_TEST=OFF",
        "-DFLTK_BUILD_EXAMPLES=OFF", "-DFLTK_BUILD_FLUID=OFF", "-DFLTK_BUILD_FLTK_OPTIONS=OFF",
        "-DFLTK_BUILD_HTML_DOCS=OFF", "-DFLTK_BUILD_PDF_DOCS=OFF",
        "-DFLTK_USE_SYSTEM_LIBPNG=OFF", "-DFLTK_USE_SYSTEM_LIBJPEG=OFF",
        "-DFLTK_USE_SYSTEM_ZLIB=OFF", "-DFLTK_OPTION_PRINT_SUPPORT=OFF",
        "-DFLTK_GRAPHICS_GDIPLUS=ON", "-DFLTK_OPTION_SVG=ON",
        "-DCFLTK_LINK_IMAGES=ON", "-DCFLTK_SINGLE_THREADED=OFF")
    run("cmake", "--build", build, "--parallel", str(jobs))
    run("cmake", "--install", build)
    version = next(p["version"] for p in metadata["packages"] if p["id"] == metadata["resolve"]["root"])
    return prefix / "lib", version


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jobs", type=int, default=min(os.cpu_count() or 1, 5))
    parser.add_argument("--test", action="store_true", help="Run offline tests before packaging")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("--jobs must be positive")
    if os.name != "nt" or os.getenv("VSCMD_ARG_TGT_ARCH") != "x64":
        parser.error("Run in an x64 MSVC developer shell")
    for tool in ("git", "cargo", "cl", "rc", "cmake", "ninja"):
        if not shutil.which(tool):
            parser.error(f"Missing build tool: {tool}")

    lib, version = native_libraries(args.jobs)
    # fltk-sys does not track changes to CFLTK_BUNDLE_DIR or the linked archives.
    # Never reuse a Rust build that embedded different static libraries.
    fingerprint = hashlib.sha256()
    for name in LIBS:
        fingerprint.update(hashlib.sha256((lib / f"{name}.lib").read_bytes()).digest())
    target = OUT / ("cargo-" + fingerprint.hexdigest()[:12])
    env = dict(os.environ, CFLTK_BUNDLE_DIR=str(lib))
    flags = ["--locked", "--release", "--target", TARGET, "--target-dir", target,
             "--jobs", str(args.jobs)]
    if args.test:
        run("cargo", "test", *flags, env=env)
    run("cargo", "build", *flags, env=env)
    binary = target / TARGET / "release" / "cuby.exe"
    actual = subprocess.check_output([binary, "--version"], text=True, timeout=15).strip()
    if actual != version:
        raise SystemExit(f"Version mismatch: expected {version}, got {actual!r}")
    print(f"Cuby {actual}")
    dest = OUT / "release" / "cuby.exe"
    dest.parent.mkdir(exist_ok=True)
    shutil.copy2(binary, dest)
    print(f"{dest} ({dest.stat().st_size / 1024:.1f} KiB)")


if __name__ == "__main__":
    main()
