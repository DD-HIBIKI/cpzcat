#!/usr/bin/env python3
"""Build a CardputerZero AppStore-compliant ARM64 .deb for CPZ Cat.

Layout (all paths match the AppStore install-path policy and the APPLaunch contract):

  usr/share/APPLaunch/bin/cpzcat                  native ARM64 renderer (Rust)
  usr/share/APPLaunch/bin/cpzbtkbd                shell wrapper -> python entry
  usr/share/APPLaunch/lib/cpzcat/cpzbtkbd.py      BLE HOGP keyboard backend
  usr/share/APPLaunch/applications/cpzcat.desktop launcher entry
  usr/share/APPLaunch/share/images/cpzcat.png     icon (100x100)

Notes
-----
* `/usr/local` is forbidden by Debian Policy 9.1.2 and by the store checker.
* A shared directory must be named after the package (`cpzcat`), so the old
  `/usr/lib/cpzbtkbd` is now `/usr/share/APPLaunch/lib/cpzcat`.
* APPLaunch resolves a relative `Exec` such as `bin/cpzcat-wrapper` under
  `/usr/share/APPLaunch`, so the desktop entry stays relocatable.
* No maintainer scripts: the store portal flags DEBIAN/postinst etc.
"""
from __future__ import annotations

import argparse
import shutil
import subprocess
from pathlib import Path

VERSION = "1.3.1"

# --- install paths (relative to the package root) --------------------------
APP_ROOT = Path("usr/share/APPLaunch")
BIN_DIR = APP_ROOT / "bin"
LIB_DIR = APP_ROOT / "lib" / "cpzcat"
DESKTOP_DIR = APP_ROOT / "applications"
ICON_DIR = APP_ROOT / "share" / "images"

RENDERER = BIN_DIR / "cpzcat"          # native Rust binary
WRAPPER = BIN_DIR / "cpzbtkbd"         # shell wrapper, launched by APPLaunch
BACKEND = LIB_DIR / "cpzbtkbd.py"      # python BLE backend
DESKTOP = DESKTOP_DIR / "cpzcat.desktop"
ICON = ICON_DIR / "cpzcat.png"


def main() -> int:
    ap = argparse.ArgumentParser(description=f"Build CPZ Cat {VERSION} ARM64 .deb")
    ap.add_argument("--version", default=VERSION, help="Package version")
    ap.add_argument("--bin", dest="cat_bin", type=Path, default=None,
                    help="Path to compiled ARM64 cpzcat binary")
    ap.add_argument("--btkbd", type=Path, default=None, help="Path to cpzbtkbd.py")
    ap.add_argument("--icon", type=Path, default=None, help="Path to 100x100 PNG icon")
    ap.add_argument("--out", type=Path, default=None, help="Output .deb file path")
    args = ap.parse_args()
    ver = args.version

    here = Path(__file__).resolve()
    project = here.parent.parent  # bt-keyboard/ (or the repo root on device)

    cat_bin = next(
        (p for p in (
            args.cat_bin,
            project / "cpzcat" / "target" / "release" / "cpzcat",
            project / "target" / "release" / "cpzcat",
        ) if p is not None and p.is_file()),
        None,
    )
    btkbd_src = next(
        (p for p in (args.btkbd, project / "cpzbtkbd.py") if p is not None and p.is_file()),
        None,
    )
    icon_src = next(
        (p for p in (args.icon, project / "icon-100.png") if p is not None and p.is_file()),
        None,
    )

    if btkbd_src is None:
        raise SystemExit("cpzbtkbd.py not found")
    if icon_src is None:
        raise SystemExit("icon-100.png not found (run mkicon.py first)")

    root = project / "packaging" / "stage"
    if root.exists():
        shutil.rmtree(root)

    for d in ("DEBIAN", BIN_DIR, LIB_DIR, DESKTOP_DIR, ICON_DIR):
        (root / d).mkdir(parents=True, exist_ok=True)

    # 1. Native ARM64 renderer -> usr/share/APPLaunch/bin/cpzcat
    if cat_bin is not None:
        shutil.copy2(cat_bin, root / RENDERER)
    else:
        (root / RENDERER).write_text(
            "#!/bin/sh\necho 'Build cpzcat on ARM64 first' >&2; exit 1\n",
            encoding="utf-8", newline="\n",
        )
    (root / RENDERER).chmod(0o755)

    # 2. BLE backend -> usr/share/APPLaunch/lib/cpzcat/cpzbtkbd.py
    shutil.copy2(btkbd_src, root / BACKEND)
    (root / BACKEND).chmod(0o755)

    # 3. Wrapper -> usr/share/APPLaunch/bin/cpzbtkbd
    (root / WRAPPER).write_text(
        "#!/bin/sh\n"
        "set -eu\n"
        "APP_DIR=$(CDPATH= cd -- \"$(dirname -- \"$0\")/..\" && pwd)\n"
        f"exec /usr/bin/python3 \"$APP_DIR/lib/cpzcat/cpzbtkbd.py\" \"$@\"\n",
        encoding="utf-8", newline="\n",
    )
    (root / WRAPPER).chmod(0o755)

    # 4. Icon -> usr/share/APPLaunch/share/images/cpzcat.png
    shutil.copy2(icon_src, root / ICON)
    (root / ICON).chmod(0o644)

    # 5. Desktop entry. Relative Exec/Icon resolve under /usr/share/APPLaunch.
    (root / DESKTOP).write_text(
        "[Desktop Entry]\n"
        "Type=Application\n"
        "Name=CPZ Cat\n"
        "Comment=KuroCat 2D/3D animated BLE HID keyboard for Cardputer Zero\n"
        "Exec=bin/cpzbtkbd\n"
        "Icon=share/images/cpzcat.png\n"
        "Terminal=false\n"
        "Categories=Utility;\n"
        "StartupNotify=false\n",
        encoding="utf-8", newline="\n",
    )
    (root / DESKTOP).chmod(0o644)

    # 6. DEBIAN/control only — no maintainer scripts (store compliance)
    (root / "DEBIAN" / "control").write_text(
        f"Package: cpzcat\n"
        f"Version: {ver}\n"
        f"Section: utils\n"
        f"Priority: optional\n"
        f"Architecture: arm64\n"
        f"Maintainer: HIBIKI <DD-HIBIKI@users.noreply.github.com>\n"
        f"Depends: python3, python3-dbus, python3-gi, bluez, libegl1, libgles2, alsa-utils, pipewire-bin\n"
        f"Description: CPZ Cat {ver} - KuroCat 2D/3D animated BLE keyboard for Cardputer Zero\n"
        f" Turns Cardputer Zero into a BLE HID over GATT (HOGP) keyboard with\n"
        f" switchable native VC4 GLES2 KuroCat 2D & 3D pets, 6 cat breeds, hardware\n"
        f" 3.5mm headphone jack auto-headset detection, mechanical keystroke audio,\n"
        f" 3-slot multi-host BLE switching, hold-ESC exit countdown, and 1x pixel HUD.\n",
        encoding="utf-8", newline="\n",
    )
    (root / "DEBIAN" / "control").chmod(0o644)

    for item in root.rglob("*"):
        if item.is_dir():
            item.chmod(0o755)

    output = args.out if args.out is not None else (project.parent / f"cpzcat_{ver}_arm64.deb")
    if shutil.which("dpkg-deb") and cat_bin is not None:
        subprocess.run(
            ["dpkg-deb", "--build", "--root-owner-group", str(root), str(output)],
            check=True,
        )
        print(f"Built {output} ({output.stat().st_size} bytes)")
    else:
        print(
            f"Staged CPZ Cat {ver} package tree at {root} "
            f"(cat_bin={'yes' if cat_bin else 'no'})"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
