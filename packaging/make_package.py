#!/usr/bin/env python3
"""Build a Debian/Raspberry Pi OS ARM64 .deb package for CPZ Cat 1.0.0.

Packages the unified KuroCat 2D animated BLE HID keyboard app:
  - /usr/local/bin/cpzcat                      (ARM64 Rust VC4/GLES2 2D renderer)
  - /usr/lib/cpzbtkbd/cpzbtkbd.py              (BLE HOGP keyboard + KuroCat launcher)
  - /usr/local/bin/cpzbtkbd                    (executable wrapper)
  - /usr/share/APPLaunch/applications/cpzcat.desktop
  - /usr/share/APPLaunch/share/images/cpzcat.png
and removes the legacy btkbd.desktop / btkbd.png entry in postinst.
"""
from __future__ import annotations

import argparse
import shutil
import subprocess
from pathlib import Path

VERSION = "1.3.1"


def main() -> int:
    ap = argparse.ArgumentParser(description=f"Build CPZ Cat {VERSION} ARM64 .deb")
    ap.add_argument("--version", default=VERSION, help="Package version")
    ap.add_argument("--bin", dest="cat_bin", type=Path, default=None,
                    help="Path to compiled ARM64 cpzcat binary")
    ap.add_argument("--btkbd", type=Path, default=None,
                    help="Path to cpzbtkbd.py")
    ap.add_argument("--icon", type=Path, default=None,
                    help="Path to 100x100 PNG icon")
    ap.add_argument("--out", type=Path, default=None,
                    help="Output .deb file path")
    args = ap.parse_args()
    ver = args.version

    here = Path(__file__).resolve()
    project = here.parent.parent  # bt-keyboard/ (or ~/cpzcat on device)

    cat_bin = next(
        (p for p in (
            args.cat_bin,
            project / "cpzcat" / "target" / "release" / "cpzcat",
            project / "target" / "release" / "cpzcat",
        ) if p is not None and p.is_file()),
        None,
    )
    btkbd_src = next(
        (p for p in (
            args.btkbd,
            project / "cpzbtkbd.py",
        ) if p is not None and p.is_file()),
        None,
    )
    icon_src = next(
        (p for p in (
            args.icon,
            project / "icon-100.png",
        ) if p is not None and p.is_file()),
        None,
    )

    if btkbd_src is None:
        raise SystemExit("cpzbtkbd.py not found")
    if icon_src is None:
        raise SystemExit("icon-100.png not found (run mkicon.py first)")

    root = project / "packaging" / "stage"
    if root.exists():
        shutil.rmtree(root)

    (root / "DEBIAN").mkdir(parents=True)
    (root / "usr/local/bin").mkdir(parents=True)
    (root / "usr/lib/cpzbtkbd").mkdir(parents=True)
    (root / "usr/share/APPLaunch/applications").mkdir(parents=True)
    (root / "usr/share/APPLaunch/share/images").mkdir(parents=True)

    # 1. Native ARM64 cpzcat renderer -> /usr/local/bin/cpzcat
    if cat_bin is not None:
        shutil.copy2(cat_bin, root / "usr/local/bin/cpzcat")
        (root / "usr/local/bin/cpzcat").chmod(0o755)
    else:
        (root / "usr/local/bin/cpzcat").write_text(
            "#!/bin/sh\necho 'Build cpzcat on ARM64 first' >&2; exit 1\n",
            encoding="utf-8",
        )
        (root / "usr/local/bin/cpzcat").chmod(0o755)

    # 2. BLE HID keyboard backend -> /usr/lib/cpzbtkbd/cpzbtkbd.py + wrapper
    shutil.copy2(btkbd_src, root / "usr/lib/cpzbtkbd/cpzbtkbd.py")
    (root / "usr/lib/cpzbtkbd/cpzbtkbd.py").chmod(0o755)

    wrapper = root / "usr/local/bin/cpzbtkbd"
    wrapper.write_text(
        "#!/bin/sh\nexec /usr/bin/python3 /usr/lib/cpzbtkbd/cpzbtkbd.py \"$@\"\n",
        encoding="utf-8",
        newline="\n",
    )
    wrapper.chmod(0o755)

    # 3. 4x-supersampled KuroCat APPLaunch icon + .desktop entry
    shutil.copy2(icon_src, root / "usr/share/APPLaunch/share/images/cpzcat.png")
    (root / "usr/share/APPLaunch/share/images/cpzcat.png").chmod(0o644)

    desktop = root / "usr/share/APPLaunch/applications/cpzcat.desktop"
    desktop.write_text(
        "[Desktop Entry]\n"
        "Type=Application\n"
        "Name=CPZ Cat\n"
        "Comment=KuroCat 2D/3D animated BLE HID keyboard for Cardputer Zero\n"
        "Exec=/usr/local/bin/cpzbtkbd\n"
        "Icon=share/images/cpzcat.png\n"
        "Terminal=false\n"
        "Categories=Utility;\n"
        "StartupNotify=false\n",
        encoding="utf-8",
        newline="\n",
    )
    desktop.chmod(0o644)

    # 4. DEBIAN control + postinst (cleans up legacy BT Keyboard desktop icon)
    control = root / "DEBIAN/control"
    control.write_text(
        f"Package: cpzcat\n"
        f"Version: {ver}\n"
        f"Section: utils\n"
        f"Priority: optional\n"
        f"Architecture: arm64\n"
        f"Maintainer: HIBIKI <DD-HIBIKI@users.noreply.github.com>\n"
        f"Depends: python3, python3-dbus, python3-gi, bluez, libegl1, libgles2, libx11-6\n"
        f"Description: CPZ Cat {ver} - KuroCat 2D/3D animated BLE keyboard for Cardputer Zero\n"
        f" Turns Cardputer Zero into a BLE HID over GATT (HOGP) keyboard with\n"
        f" switchable native VC4 GLES2 KuroCat 2D & 3D pets, 6 cat breeds, hardware\n"
        f" 3.5mm headphone jack auto-headset detection, mechanical keystroke audio,\n"
        f" 3-slot multi-host BLE switching, hold-ESC exit countdown, and 1x pixel HUD.\n",
        encoding="utf-8",
        newline="\n",
    )
    control.chmod(0o644)

    postinst = root / "DEBIAN/postinst"
    postinst.write_text(
        "#!/bin/sh\n"
        "set -e\n"
        "# Remove legacy standalone BT Keyboard launcher entry (superseded by CPZ Cat)\n"
        "rm -f /usr/share/APPLaunch/applications/btkbd.desktop \\\n"
        "      /usr/share/APPLaunch/share/images/btkbd.png\n"
        "exit 0\n",
        encoding="utf-8",
        newline="\n",
    )
    postinst.chmod(0o755)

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
