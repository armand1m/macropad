# A tour of what the engine can do: every LED effect, typing, a macro, tap-hold,
# the mouse, and a combo. `push4 upload examples/demo.p4`

device {
  tapping_term 250ms
  combo_term 50ms
  brightness 160
}

# Media keys over a rainbow; each press ripples out to the neighbouring keys.
layer media color #ff0000 idle rainbow(24, 60) press ripple(400ms, white) {
  k1 media volume_down
  k2 media play_pause
  k3 media volume_up
  k4 tap layer next | hold { wait 3s  bootloader }
}

# Typing: tap k1 to type, hold it for Shift. k2 runs a macro with a pause in it.
layer typing color #0050ff idle breathe(3s) press flash(150ms, white) {
  k1 tap type "push4 " | hold shift
  k2 { type "hello"  wait 300ms  type " world" }
  k3 media play_pause
  k4 tap layer next | hold { wait 3s  bootloader }
}

layer tracks color #ff0078 idle gradient(#0078ff) press fade(500ms, #ffc800) {
  k1 media prev
  k2 media play_pause
  k3 media next
  k4 tap layer next | hold { wait 3s  bootloader }
}

# Mouse: click, and scroll or move for as long as the key is held.
layer mouse color #00ff3c idle solid(#003c0f) press fade(200ms) {
  k1 mouse click left
  k2 mouse scroll -2 repeat 40ms
  k3 mouse move 0,-6 repeat 10ms
  k4 tap layer next | hold { wait 3s  bootloader }
}

# Keys 1 and 3 together, on any layer.
combo k1+k3 -> media mute
