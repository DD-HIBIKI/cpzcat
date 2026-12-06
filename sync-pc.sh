#!/bin/sh
# sync-pc.sh —— 一条命令把 BT Keyboard 同步到「设备 + PC 仓库」，并三处校验 md5
#
#   sh sync-pc.sh            生成图标 → 装设备 → 推 PC → 校验
#   sh sync-pc.sh --check    只比对三处 md5，不动任何文件
#   sh sync-pc.sh --device   只装设备
#   sh sync-pc.sh --pc       只推 PC
#
# 环境变量：DEV（默认 cpz）、PCDIR（PC 侧目标目录，默认 $HOME/cpzcat）
set -e

SRC=$(cd "$(dirname "$0")" && pwd)
DEV=${DEV:-cpz}
PCDIR=${PCDIR:-$HOME/cpzcat}
FILES="cpzbtkbd.py install.sh mkicon.py sync-pc.sh"
TARBALL=/tmp/btkbd-sync.tgz

say() { printf '%s\n' "$*"; }
md5of() { md5sum "$1" 2>/dev/null | awk '{print $1}'; }

local_md5() { md5of "$SRC/cpzbtkbd.py"; }
dev_md5()   { ssh "$DEV" 'md5sum /usr/lib/cpzbtkbd/cpzbtkbd.py 2>/dev/null' 2>/dev/null | awk '{print $1}'; }

# 把源码 + README/图标打成包，走 psh 的 stdin（base64）推过去，返回 PC 侧 md5
push_pc() {
    tmp=$(mktemp -d)
    cp "$SRC/cpzbtkbd.py" "$SRC/install.sh" "$SRC/mkicon.py" "$SRC/sync-pc.sh" "$tmp/"
    cp "$SRC/dist/README.md" "$tmp/README.md"
    cp "$SRC/dist/icon-100.png" "$tmp/icon-100.png"
    tar czf "$TARBALL" -C "$tmp" .
    rm -rf "$tmp"

    base64 -w0 "$TARBALL" | psh "\$b=[Console]::In.ReadToEnd(); \$t=[IO.Path]::GetTempFileName(); [IO.File]::WriteAllBytes(\$t,[Convert]::FromBase64String(\$b.Trim())); \$d=\"$PCDIR\"; New-Item -ItemType Directory -Force \$d | Out-Null; tar -xzf \$t -C \$d; Remove-Item \$t -Force; (Get-FileHash \"\$d\\cpzbtkbd.py\" -Algorithm MD5).Hash.ToLower()" 2>/dev/null | tail -1
}

gen_icon() {
    ( cd "$SRC" && python3 mkicon.py >/dev/null && cp /tmp/btkbd.png "$SRC/dist/icon-100.png" )
}

check() {
    L=$(local_md5); D=$(dev_md5)
    P=$(md5sum "$SRC/dist/cpzbtkbd.py" 2>/dev/null | awk '{print $1}')
    say ""
    say "  iSH 源码   ${L:-?}"
    say "  设备       ${D:-?（连不上）}"
    say "  PC(本地记录) ${P:-?}"
    if [ "$L" = "$D" ] && [ "$L" = "$P" ]; then
        say "  ✓ 三处一致"
        return 0
    fi
    say "  ✗ 存在不一致——如果刚改过代码：sh $0 ; 如果只是想确认 PC 现状：sh $0 --pc 后再本命令"
    return 1
}

MODE=${1:-all}
case "$MODE" in
    --check) check; exit $? ;;
    --device) gen_icon; say "== 装设备 $DEV"; sh "$SRC/install.sh" | tail -3; check; exit $? ;;
    --pc) ;;
    all) gen_icon; say "== 装设备 $DEV"; sh "$SRC/install.sh" | tail -3 ;;
    *) say "用法: sh $0 [--check|--device|--pc]"; exit 2 ;;
esac

say "== 推 PC  $PCDIR"
PC=$(push_pc || true)
say "== 校验"
L=$(local_md5); D=$(dev_md5)
say "  本地 $L"
say "  设备 ${D:-?}"
say "  PC   ${PC:-?（psh 失败 / PC 睡着了？）}"
if [ "$PC" = "$L" ]; then cp "$SRC/cpzbtkbd.py" "$SRC/dist/cpzbtkbd.py"; fi
if [ "$L" = "$D" ] && [ "$L" = "$PC" ]; then
    say "  ✓ 三处一致"
else
    say "  ✗ 有不一致，见上表的 md5"
    exit 1
fi
say ""
say "提示：PC 侧如需入库 —— psh 'cd $PCDIR; git status --short' 然后 git add/commit"
