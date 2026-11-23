#!/bin/sh
# Install cpzbtkbd on the Cardputer Zero (run from iSH: sh install.sh)
set -e
DEV=${DEV:-cpz}
DIR=$(dirname "$0")

echo "== copy files =="
scp -q "$DIR/cpzbtkbd.py" "$DIR/mkicon.py" "$DEV:/tmp/"

echo "== install =="
ssh "$DEV" 'set -e
  sudo -n mkdir -p /usr/lib/cpzbtkbd
  sudo -n install -m 755 /tmp/cpzbtkbd.py /usr/lib/cpzbtkbd/cpzbtkbd.py
  printf "#!/bin/sh\nexec /usr/bin/python3 /usr/lib/cpzbtkbd/cpzbtkbd.py \"\$@\"\n" | sudo -n tee /usr/local/bin/cpzbtkbd >/dev/null
  sudo -n chmod 755 /usr/local/bin/cpzbtkbd
  python3 /tmp/mkicon.py >/dev/null
  sudo -n install -m 644 /tmp/btkbd.png /usr/share/APPLaunch/share/images/btkbd.png
  sudo -n tee /usr/share/APPLaunch/applications/btkbd.desktop >/dev/null <<"EOF"
[Desktop Entry]
Type=Application
Name=BT Keyboard
Comment=Use the Cardputer as a Bluetooth (BLE) keyboard
Exec=/usr/local/bin/cpzbtkbd
Icon=share/images/btkbd.png
Terminal=true
Categories=Utility;
StartupNotify=false
EOF
  sudo -n chmod 644 /usr/share/APPLaunch/applications/btkbd.desktop
  ls -l /usr/lib/cpzbtkbd/cpzbtkbd.py /usr/local/bin/cpzbtkbd /usr/share/APPLaunch/share/images/btkbd.png'
echo "done"
