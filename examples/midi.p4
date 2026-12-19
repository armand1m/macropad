# A small MIDI controller: drum pads, a chord, preset changes and a sustain pedal.
#   push4 upload examples/midi.p4      (needs engine firmware 0.3 or later)
#   push4 sim examples/midi.p4 --script "tap 1; tap 4; hold 1+2+3 300ms"

device {
  tapping_term 200ms
  brightness 160
}

# General MIDI drums on channel 10. Each pad plays while it is held.
layer drums color #ff3c00 idle solid(dim(layer)) press flash(120ms, white) {
  k1 midi note 36 velocity 110 channel 10     # kick
  k2 midi note 38 velocity 100 channel 10     # snare
  k3 midi note 42 velocity 90 channel 10      # closed hi-hat
  k4 tap layer next | hold { wait 3s  bootloader }
}

# Keys: a C major chord split over three keys.
layer keys color #b400ff idle breathe(3s) press fade(400ms) {
  k1 midi note c4
  k2 midi note e4
  k3 midi note g4
  k4 tap layer next | hold { wait 3s  bootloader }
}

# Presets on channel 1, and the sustain pedal: tap k3 to press it, hold k3 to lift it.
layer presets color #00ff3c idle solid(dim(layer)) press fade(300ms) {
  k1 midi program 0
  k2 midi program 1
  k3 tap midi cc 64 127 | hold midi cc 64 0
  k4 tap layer next | hold { wait 3s  bootloader }
}
