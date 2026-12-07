#!/bin/bash
# OpenDeck on an RK3326 handheld (R36S, R36 Ultra and kin), launched from
# the Ports menu (EmulationStation runs any script in ports/; PortMaster is
# used when present, not needed).  Goes in ports/ next to the opendeck/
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

# The pad's layout: PortMaster's when it is installed, else our own copy of
# the RK3326 handhelds' lines (from ArkOS 2.0, Nintendo layout: A is the
# right-hand face button).  PortMaster is optional.
if [ -z "$sdl_controllerconfig" ]; then
  sdl_controllerconfig="190000004b4800000111000000010000,retrogame_joypad,a:b1,b:b0,x:b2,y:b3,back:b8,start:b9,rightstick:b12,leftstick:b11,dpleft:b15,dpdown:b14,dpright:b16,dpup:b13,leftshoulder:b4,lefttrigger:b6,rightshoulder:b5,righttrigger:b7,leftx:a0,lefty:a1,rightx:a2,righty:a3,platform:Linux,
190000004b4800000011000000010000,GO-Super Gamepad,x:b2,a:b1,b:b0,y:b3,back:b12,start:b13,dpleft:b10,dpdown:b9,dpright:b11,dpup:b8,leftshoulder:b4,lefttrigger:b6,rightshoulder:b5,righttrigger:b7,leftstick:b14,rightstick:b15,leftx:a0,lefty:a1,rightx:a2,righty:a3,platform:Linux,"
fi
export SDL_GAMECONTROLLERCONFIG="$sdl_controllerconfig"
export SDL_VIDEODRIVER=${SDL_VIDEODRIVER:-KMSDRM}
export SDL_RENDER_DRIVER=${SDL_RENDER_DRIVER:-opengles2}   # the Mali draws; never SDL's software renderer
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
