#!/bin/sh
# OpenDeck remote: started at every boot by opendeck-remote.service
# (/storage/.config/system.d, installed by `deploy/r36/r36sh.py --install-remote`).
#
# - The OTG port as a host (a powered hub: USB Ethernet or a Wi-Fi dongle,
#   audio interfaces, MIDI), unless USB Link has made it a device.
# - A root shell that dials each computer in opendeck/dial-hosts.txt (port
#   4444), again every 3 s: `R36SH_HOST=<that computer> deploy/r36/r36sh.py`.
#   No SSH server on this EmuELEC, and its bash can't read commands from a
#   socket: bash opens the connection, busybox sh runs the commands.

OD=/storage/roms/ports/opendeck
B=$(command -v bash)
S=$(command -v sh)

# USB network drivers this kernel lacks (ASIX AX88179, CDC Ethernet/NCM),
# built for it by deploy/r36/kmod/build.sh.  insmod refuses a module built
# for another kernel, so after an EmuELEC update they just don't load.
for m in usbnet ax88179_178a cdc_ether cdc_ncm; do
  [ -f /storage/opendeck-kmod/$m.ko ] && insmod /storage/opendeck-kmod/$m.ko 2>/dev/null
done

if [ -z "$(cat /sys/kernel/config/usb_gadget/*/UDC 2>/dev/null)" ]; then
  for m in /sys/devices/platform/*/*usb2-phy*/otg_mode; do
    [ -e "$m" ] && echo host > "$m"
  done
fi

while true; do
  for h in $(grep -v '^#' "$OD/dial-hosts.txt" 2>/dev/null); do
    $B --norc --noprofile -c "exec 3<>/dev/tcp/$h/4444 && exec $S <&3 >&3 2>&3" 2>/dev/null
  done
  sleep 3
done
