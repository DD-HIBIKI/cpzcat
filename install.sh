#!/bin/sh
# install.sh —— 把 BT Keyboard 装到 Cardputer Zero（从 iSH 跑：sh install.sh）
#
#   默认用 sudo -n（免密）。若设备要密码：
#       SUDO_PASS='设备密码' sh install.sh
#   （密码走 ssh 的 stdin 交给 sudo -S，不会出现在任何命令行/进程表里）
#
# 环境变量：DEV（默认 cpz）
set -e
DEV=${DEV:-cpz}
DIR=$(cd "$(dirname "$0")" && pwd)

# 密码优先级：$SUDO_PASS > $PASSFILE（默认 shared/cardputer-zero/.device_pass，600）> sudo -n
PASSFILE=${PASSFILE:-$(dirname "$DIR")/.device_pass}
if [ -z "$SUDO_PASS" ] && [ -r "$PASSFILE" ]; then
    SUDO_PASS=$(cat "$PASSFILE")
fi

echo "== copy files =="
scp -q "$DIR/cpzbtkbd.py" "$DIR/icon-100.png" "$DEV:/tmp/"

cat > /tmp/cpzbtkbd-install.sh <<'REMOTE'
#!/bin/sh
set -e
mkdir -p /usr/share/APPLaunch/lib/cpzcat /usr/share/APPLaunch/bin
install -m 755 /tmp/cpzbtkbd.py /usr/share/APPLaunch/lib/cpzcat/cpzbtkbd.py
if [ -x /home/pi/cpzcat/target/release/cpzcat ]; then
    install -m 755 /home/pi/cpzcat/target/release/cpzcat /usr/share/APPLaunch/bin/cpzcat
fi
printf '#!/bin/sh\nexec /usr/bin/python3 /usr/share/APPLaunch/lib/cpzcat/cpzbtkbd.py "$@"\n' \
    > /usr/share/APPLaunch/bin/cpzbtkbd
chmod 755 /usr/share/APPLaunch/bin/cpzbtkbd
install -m 644 /tmp/icon-100.png /usr/share/APPLaunch/share/images/cpzcat.png
cat > /usr/share/APPLaunch/applications/cpzcat.desktop <<'EOF'
[Desktop Entry]
Type=Application
Name=CPZ Cat
Comment=KuroCat 2D animated BLE HID keyboard for Cardputer Zero
Exec=/usr/share/APPLaunch/bin/cpzbtkbd
Icon=share/images/cpzcat.png
Terminal=true
Categories=Utility;
StartupNotify=false
EOF
chmod 644 /usr/share/APPLaunch/applications/cpzcat.desktop
rm -f /usr/share/APPLaunch/applications/btkbd.desktop /usr/share/APPLaunch/share/images/btkbd.png
ls -l /usr/share/APPLaunch/lib/cpzcat/cpzbtkbd.py /usr/share/APPLaunch/bin/cpzbtkbd \
      /usr/share/APPLaunch/bin/cpzcat /usr/share/APPLaunch/share/images/cpzcat.png
REMOTE

scp -q /tmp/cpzbtkbd-install.sh "$DEV:/tmp/cpzbtkbd-install.sh"

echo "== install =="
if [ -n "$SUDO_PASS" ]; then
    printf '%s\n' "$SUDO_PASS" | ssh "$DEV" 'sudo -S -p "" sh /tmp/cpzbtkbd-install.sh'
else
    ssh "$DEV" 'sudo -n sh /tmp/cpzbtkbd-install.sh' || {
        echo "需要密码：SUDO_PASS='设备密码' sh $0" >&2
        echo "（或一次性加免密规则，见 README「免密安装」）" >&2
        exit 1
    }
fi
echo "done（图标需要重启启动器才刷新：sudo systemctl --user restart APPLaunch.service）"
