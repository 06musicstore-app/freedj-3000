#!/bin/bash
# A shell on the handheld's screen, typed on a USB keyboard (the OTG port, or
# a powered hub).  `exit` returns to the menu.  For looking at the device:
# dmesg, ip a, lsusb, cat /proc/asound/cards ...
#
# The keyboard needs to be plugged in before this starts.
tty=/dev/tty1
printf '\033c' > $tty
setterm --blank 0 --cursor on > $tty 2>/dev/null
chvt 1 2>/dev/null
{
  echo "OpenDeck terminal on $(uname -n) - type 'exit' to go back"
  echo "dmesg | tail, ip a, lsusb, cat /proc/asound/cards"
  echo
} > $tty
cd /storage 2>/dev/null || cd /
# (No setsid -w: EmuELEC's busybox setsid has no -w, and the script ended at
# once.)  Errors go to opendeck/terminal.txt.
here="$(cd "$(dirname "$0")" && pwd)"
log=/tmp/terminal.txt; for d in "$here/opendeck" "$here/../ports/opendeck" /storage/roms/ports/opendeck; do [ -d "$d" ] && { log="$d/terminal.txt"; break; }; done
{ date; ls /dev/input/by-id 2>&1; } > "$log"
TERM=linux bash -i < $tty > $tty 2>>"$log"
echo "bash ended: $?" >> "$log"; sync
printf '\033c' > $tty
