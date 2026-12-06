# SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Puts librstx into the wheel, as rstx/_lib/.

The library is the file ``RSTX_LIBRARY`` names, or else, in a checkout of
the rstx repository with cargo-c installed, one that ``cargo cbuild``
builds. The wheel is tagged ``py3-none-<platform>``: the package is pure
Python (ctypes), so one wheel serves every Python version. Without a
library the wheel is pure and uses the system's librstx.
"""

from __future__ import annotations

import os
import pathlib
import shutil
import subprocess
import sys
import sysconfig
from typing import Any

from hatchling.builders.hooks.plugin.interface import BuildHookInterface

LIBRARY_NAME = {"win32": "rstx.dll", "darwin": "librstx.dylib"}.get(sys.platform, "librstx.so")


def _platform_tag() -> str:
    return sysconfig.get_platform().replace("-", "_").replace(".", "_")


class CustomBuildHook(BuildHookInterface):  # type: ignore[type-arg]
    PLUGIN_NAME = "custom"

    def _library(self) -> pathlib.Path | None:
        path = os.environ.get("RSTX_LIBRARY")
        if path:
            return pathlib.Path(path)
        root = pathlib.Path(self.root).resolve().parents[1]
        if not (root / "crates" / "rstx-capi").is_dir() or shutil.which("cargo-cbuild") is None:
            return None
        subprocess.run(
            ["cargo", "cbuild", "-p", "rstx-capi", "--profile", "release-capi", "--library-type", "cdylib"],
            cwd=root,
            check=True,
        )
        stem, _, ext = LIBRARY_NAME.partition(".")
        # macOS may version the name (librstx.0.1.0.dylib).
        built = sorted((root / "target").glob(f"*/release-capi/{stem}*.{ext}"))
        if not built:
            raise RuntimeError(f"cargo cbuild did not produce {LIBRARY_NAME}")
        return built[0]

    def initialize(self, version: str, build_data: dict[str, Any]) -> None:
        if self.target_name != "wheel":
            return
        library = self._library()
        if library is None:
            return
        build_data["force_include"][str(library.resolve())] = f"rstx/_lib/{LIBRARY_NAME}"
        build_data["pure_python"] = False
        build_data["tag"] = f"py3-none-{_platform_tag()}"
