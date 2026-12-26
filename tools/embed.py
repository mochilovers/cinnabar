import concurrent.futures
import os
import pathlib
import shutil
import subprocess
import sys
import time

USAGE = "usage: embed.py <folder to build in> [part of a name ...]"
HERE = pathlib.Path(__file__).resolve().parent.parent
MSVC = {"x64": "x86_64-pc-windows-msvc", "Win32": "i686-pc-windows-msvc"}
GNU = "x86_64-pc-windows-gnu"
RUNTIMES = {
    "mt": "MultiThreaded$<$<CONFIG:Debug>:Debug>",
    "md": "MultiThreaded$<$<CONFIG:Debug>:Debug>DLL",
}


def run(log, *args, cwd=None, env=None):
    with open(log, "a", encoding="utf-8", errors="replace") as out:
        out.write("\n> " + " ".join(map(str, args)) + "\n")
        out.flush()
        code = subprocess.run([str(a) for a in args], cwd=cwd, env=env, stdout=out, stderr=subprocess.STDOUT).returncode
    if code:
        raise RuntimeError(f"{args[0]} ended with {code}")


def visual_studio(*args):
    where = pathlib.Path(os.environ["ProgramFiles(x86)"]) / "Microsoft Visual Studio/Installer/vswhere.exe"
    said = subprocess.run([where, "-latest", *args], capture_output=True, text=True, check=True).stdout
    return said.split("\n")[0].strip()


def studio():
    version = visual_studio("-property", "installationVersion").split(".")[0]
    return {"16": ("vs2019", "Visual Studio 16 2019"), "17": ("vs2022", "Visual Studio 17 2022")}.get(
        version, ("vs2026", "Visual Studio 18 2026"))


def prompt(arch):
    batch = pathlib.Path(visual_studio("-property", "installationPath")) / "VC/Auxiliary/Build/vcvarsall.bat"
    said = subprocess.run(f'"{batch}" {arch} >nul && set', shell=True, capture_output=True, text=True, check=True).stdout
    return dict(line.split("=", 1) for line in said.splitlines() if "=" in line)


def clang_cl(name, folder, source, arch, flags, cargo):
    env = prompt("x64" if arch == "x64" else "x64_x86")
    cmake(name, folder, source, False, flags, ("Release",), cargo, env=env)


def cmake(name, folder, source, shared, flags, configs, cargo, tests=True, env=None):
    log = folder / f"{name}.log"
    build = folder / name
    run(log, "cmake", "-S", source, "-B", build, f"-DCINNABAR_CARGO_DIR={cargo}", f"-DCINNABAR_SHARED={'ON' if shared else 'OFF'}",
        *(["-DCINNABAR_TESTS=ON"] if tests else []), *flags, env=env)
    for config in configs:
        run(log, "cmake", "--build", build, "--config", config, env=env)
        if tests:
            run(log, "ctest", "--test-dir", build, "-C", config, "--output-on-failure", "--no-tests=error")
        else:
            host = next(p for p in [build / config / "host.exe", build / "host.exe", build / "host"] if p.exists())
            run(log, host)


def premake(name, folder, source):
    log = folder / f"{name}.log"
    where = source / "capi/examples/premake"
    tool = visual_studio("-requires", "Microsoft.Component.MSBuild", "-find", "MSBuild/**/Bin/MSBuild.exe")
    run(log, "premake5", studio()[0], cwd=where)
    solution = next((where / "build").glob("example.sln*"))
    for platform in MSVC:
        for config in ("Debug", "Release"):
            run(log, tool, solution, f"/p:Platform={platform}", f"/p:Configuration={config}", "/m", "/v:m", "/nologo")
            run(log, where / "build/bin" / platform / config / "host.exe")


def premake_gcc(name, folder, source):
    log = folder / f"{name}.log"
    where = shutil.copytree(source / "capi/examples/premake", source / "capi/examples/premake-gcc", ignore=shutil.ignore_patterns("build"))
    run(log, "premake5", "gmake", cwd=where)
    for config in ("debug", "release"):
        run(log, "mingw32-make", "-C", where / "build", f"config={config}_x64")
        run(log, where / "build/bin/x64" / config.capitalize() / "host.exe")


def together(name, folder, source):
    log = folder / f"{name}.log"
    cargo = folder / "cargo-together"
    targets = [part for target in MSVC.values() for part in ("--target", target)]
    run(log, "cargo", "build", "--release", *targets, "--target-dir", cargo, cwd=source / "capi/examples/together")
    tests = source / "capi/tests"
    libs = ["kernel32", "ntdll", "userenv", "ws2_32", "dbghelp", "synchronization"]
    for arch, target in MSVC.items():
        env = prompt("x64" if arch == "x64" else "x64_x86")
        tool = shutil.which("cl", path=next(env[key] for key in env if key.lower() == "path"))
        for runtime in RUNTIMES:
            build = folder / name / f"{arch}-{runtime}"
            build.mkdir(parents=True)
            for file, flags in (("plain.c", ["/std:c11"]), ("wrapped.cpp", ["/std:c++17", "/EHsc"])):
                run(log, tool, "/nologo", "/W4", "/WX", f"/{runtime.upper()}", *flags, f"/I{source / 'capi/include'}", tests / file,
                    "/Fe:test.exe", "/link", cargo / target / "release/together.lib", *[f"{lib}.lib" for lib in libs], cwd=build, env=env)
                run(log, build / "test.exe", tests)


def cargo_build(name, folder, source, target, cargo):
    runtime = ["--", "-C", "target-feature=+crt-static"] if "msvc" in target else []
    run(folder / f"{name}.log", "cargo", "rustc", "--lib", "--release", "--locked", "--package", "cinnabar-c", "--crate-type", "staticlib,cdylib",
        "--target", target, "--target-dir", cargo, *runtime, cwd=source)


def main():
    if len(sys.argv) < 2:
        sys.exit(USAGE)
    folder = pathlib.Path(sys.argv[1]).resolve()
    wanted = sys.argv[2:]
    folder.mkdir(parents=True, exist_ok=True)
    source = folder / "cinnabar"
    if source.exists():
        sys.exit(f"{source} is there already: give a folder with no checkout in it")
    subprocess.run(["git", "clone", "--quiet", "--no-local", HERE, source], check=True)
    commit = subprocess.run(["git", "-C", HERE, "rev-parse", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    subprocess.run(["git", "-C", source, "checkout", "--quiet", commit], check=True)
    cargo = folder / "cargo"
    example = source / "capi/examples/cmake"
    msvc = ["-G", studio()[1], "-A"]
    both = ("Debug", "Release")
    jobs = {}
    for arch in MSVC:
        for runtime, flag in RUNTIMES.items():
            jobs[f"static-{runtime}-{arch}"] = (cmake, source, False, [*msvc, arch, f"-DCMAKE_MSVC_RUNTIME_LIBRARY={flag}"], both, cargo)
        jobs[f"dll-md-{arch}"] = (cmake, source, True, [*msvc, arch], both, cargo)
        clang = ["-G", "Ninja", "-DCMAKE_BUILD_TYPE=Release", "-DCMAKE_C_COMPILER=clang-cl", "-DCMAKE_CXX_COMPILER=clang-cl"]
        if arch == "Win32":
            clang += ["-DCMAKE_C_FLAGS=-m32", "-DCMAKE_CXX_FLAGS=-m32 /EHsc"]
        jobs[f"clang-cl-{arch}"] = (clang_cl, source, arch, clang, cargo)
        jobs[f"example-ltcg-{arch}"] = (
            cmake, example, False,
            [*msvc, arch, "-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON", f"-DCMAKE_MSVC_RUNTIME_LIBRARY={RUNTIMES['mt']}"],
            ("Release",), cargo, False)
        jobs[f"example-dll-{arch}"] = (cmake, example, True, [*msvc, arch], ("Release",), cargo, False)
    gnu = ["-G", "Ninja", "-DCMAKE_C_COMPILER=gcc", "-DCMAKE_CXX_COMPILER=g++", "-DCMAKE_BUILD_TYPE=Release"]
    jobs["mingw-static"] = (cmake, source, False, gnu, ("Release",), cargo)
    jobs["mingw-dll"] = (cmake, source, True, gnu, ("Release",), cargo)
    jobs["fetched"] = (
        cmake, example, False, [*msvc, "x64", f"-DCINNABAR_FROM={source.as_uri()}", f"-DCINNABAR_TAG={commit}"], ("Release",), cargo, False)
    jobs["premake"] = (premake, source)
    jobs["premake-gcc"] = (premake_gcc, source)
    jobs["together"] = (together, source)
    jobs = {name: job for name, job in jobs.items() if not wanted or any(part in name for part in wanted)}

    failed = []
    began = time.time()

    def go(name):
        start = time.time()
        work, *rest = jobs[name]
        try:
            work(name, folder, *rest)
            return name, None, time.time() - start
        except Exception as why:
            return name, why, time.time() - start

    alone = [name for name in jobs if name in ("premake", "premake-gcc", "fetched", "together")]
    shared = [name for name in jobs if name not in alone]
    first = {f"cargo-{target}": (cargo_build, source, target, cargo) for target in [*MSVC.values(), GNU]} if shared else {}
    jobs.update(first)
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
        early = [pool.submit(go, name) for name in [*first, *alone]]
        concurrent.futures.wait(early[:len(first)])
        for done in early + [pool.submit(go, name) for name in shared]:
            name, why, took = done.result()
            print(f"{name}: {why or 'ok'}, {took:.0f} s")
            if why:
                failed.append(name)
    print(f"{len(jobs) - len(failed)} of {len(jobs)} in {time.time() - began:.0f} s, each one's words in {folder}")
    for name in failed:
        print(f"\n{name}:")
        lines = open(folder / f"{name}.log", encoding="utf-8", errors="replace").readlines()
        print("".join([line for line in lines if "error" in line.lower()][:8] + ["...\n"] + lines[-10:]))
    sys.exit(bool(failed))


main()
