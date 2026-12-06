# Third-party notices

## KuroCat

- Upstream: https://github.com/qianyiai/KuroCat
- Licence: MIT
- Copyright: © qianyiai and KuroCat contributors

Portions of this project are derived from KuroCat:

- **2D engine** (`cpzcat/src/cat2d.rs`) — port of `src/catEngine.ts`, `src/catNameTag2d.ts`
  and `src/keyboardLayout.ts` (spring spine, bezier ears, gaze, keyboard layout).
- **3D engine** (`cpzcat/src/cat3d.rs`) — port of `src/catEngine3d.ts`, `src/furShader3d.ts`
  and `src/keyboard3d.ts` (procedural meshes, fur/eye shading, 67-key keyboard).
- **Skin palettes** (`cpzcat/src/skin.rs`) — the six official coats and their palettes.
- **Key sounds** (`cpzcat/src/typing_sounds.bin`) — the mechanical switch samples shipped with
  KuroCat, repacked by `cpzcat/scripts/pack_typing_sounds.py`.
- **Artwork references** (`cpzcat/assets/*`) — the seat sprite and its relief bake used by the
  early prototype in `proto/`.

The MIT licence text of KuroCat applies to those portions. If you redistribute this project or a
build of it, keep this notice and the upstream MIT copyright line.

## Others

- Fonts, icons and any other assets not listed above are original to this project.

---

Portions of this project are derived from KuroCat (MIT), © qianyiai and
contributors. The upstream MIT licence applies to those portions;
this project's own code is MIT licensed as stated in LICENSE.
