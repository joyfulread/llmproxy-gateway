import subprocess


__all__ = [
    "cargo_build_release",
]


def cargo_build_release():
    subprocess.Popen([
        "cargo",
        "build",
        "--release",
        "--all-targets"
    ]).wait()
