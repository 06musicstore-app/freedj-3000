#!/bin/bash
# OpenDeck on an RK3326 handheld (R36S, R36 Ultra and kin), launched from
# the Ports menu as a PortMaster port.  Goes in ports/ next to the opendeck/
# folder that holds the binary (deploy/r36/package.sh makes both).
#
# Music: ports/opendeck/music/, or /roms/music if that exists.

XDG_DATA_HOME=${XDG_DATA_HOME:-$HOME/.local/share}
if   [ -d "/opt/system/Tools/PortMaster/" ]; then controlfolder="/opt/system/Tools/PortMaster"
elif [ -d "/opt/tools/PortMaster/" ];        then controlfolder="/opt/tools/PortMaster"
elif [ -d "$XDG_DATA_HOME/PortMaster/" ];    then controlfolder="$XDG_DATA_HOME/PortMaster"
else controlfolder="/roms/ports/PortMaster"; fi

# PortMaster's per-device setup: $directory (roms root), the pad's SDL
# mapping ($sdl_controllerconfig), $ESUDO.
if [ -f "$controlfolder/control.txt" ]; then
  source "$controlfolder/control.txt"
  get_controls
fi
directory=${directory:-roms}
GAMEDIR="/$directory/ports/opendeck"
cd "$GAMEDIR" || exit 1
mkdir -p music

[ -n "$sdl_controllerconfig" ] && export SDL_GAMECONTROLLERCONFIG="$sdl_controllerconfig"
export SDL_VIDEODRIVER=${SDL_VIDEODRIVER:-KMSDRM}
export HOME="$GAMEDIR"                       # settings + analysis cache stay in the port folder

export OPENDECK_RENDERER=sdl                 # KMSDRM + SDL_RenderGeometry; no Vulkan on these boards
export OPENDECK_FULLSCREEN=1
export OPENDECK_BARE_SCREEN=1                # the deck's screen only: the controls are the pad
export OPENDECK_HIDE_CURSOR=1
export OPENDECK_STRETCH=wsola                # four Cortex-A35s: the light stretcher
export OPENDECK_DVS=off
export OPENDECK_MLOCK=0                      # 1 GB of RAM: don't pin the whole process
if [ -d /roms/music ]; then export OPENDECK_MUSIC=/roms/music; else export OPENDECK_MUSIC="$GAMEDIR/music"; fi

./opendeck 2>&1 | tee "$GAMEDIR/log.txt"

[ -n "$(type -t pm_finish)" ] && pm_finish
printf "\033c" > /dev/tty1 2>/dev/null
