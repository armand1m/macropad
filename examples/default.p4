# The layout the Push-4 ships with: four layers, cycled by tapping key 4.
#   push4 check examples/default.p4     validate
#   push4 upload examples/default.p4    try it live (RAM only; add --save to keep it)

device {
  tapping_term 200ms      # shorter than this is a tap, longer is a hold
  combo_term 50ms
  brightness 160          # 0-255, or a percentage like 63%
}

palette {
  ocean  #0050ff
  mint   #00ff3c
  amber  #ffc800
  violet #b400ff
}

# Every layer: dim glow at rest, full colour on press fading out over 300 ms.
# Key 4 is the same everywhere: tap for the next layer, hold 3 s for the bootloader.

layer media color ocean idle solid(dim(layer)) press fade(300ms) {
  k1 media prev
  k2 media play_pause
  k3 media next
  k4 tap layer next | hold { wait 3s  bootloader }
}

layer volume color mint idle solid(dim(layer)) press fade(300ms) {
  k1 media volume_down
  k2 media mute
  k3 media volume_up
  k4 tap layer next | hold { wait 3s  bootloader }
}

layer edit color amber idle solid(dim(layer)) press fade(300ms) {
  k1 cmd+c
  k2 cmd+v
  k3 cmd+z
  k4 tap layer next | hold { wait 3s  bootloader }
}

layer system color violet idle solid(dim(layer)) press fade(300ms) {
  k1 cmd+space            # Spotlight
  k2 cmd+shift+4          # screenshot a selection
  k3 ctrl+cmd+q           # lock screen
  k4 tap layer next | hold { wait 3s  bootloader }
}
