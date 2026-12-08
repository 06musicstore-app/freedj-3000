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
TERM=linux setsid -w bash -i < $tty > $tty 2>&1
printf '\033c' > $tty
