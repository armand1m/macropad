"""Get the Push-4 into the CH552 USB bootloader (4348:55e0) before flashing.

- Stock MIDI firmware (1209:CAC1): a 1200-baud "touch" on its serial port makes it jump
  to the bootloader.
- This firmware (HID only): hold key 4 for 3 seconds (LEDs go orange), or hold key 1
  while plugging the board in.
Waits up to 60 s for the bootloader to appear.
"""
import glob, subprocess, sys, time

BOOT = ("17224", "21984")          # 0x4348:0x55e0 in decimal, as ioreg prints it


def usb_ids():
    out = subprocess.run(["ioreg", "-p", "IOUSB", "-l", "-w0"],
                         capture_output=True, text=True).stdout
    ids, vid = set(), None
    for line in out.splitlines():
        if '"idVendor" = ' in line:
            vid = line.split("=")[1].strip()
        elif '"idProduct" = ' in line and vid:
            ids.add((vid, line.split("=")[1].strip()))
    return ids


def in_bootloader():
    # Match on the product ID alone: while macOS is still deciding whether to allow a
    # new accessory, ioreg can omit or zero its idVendor.
    out = subprocess.run(["ioreg", "-p", "IOUSB", "-l", "-w0"],
                         capture_output=True, text=True).stdout
    return any(l.split("=")[1].strip() == BOOT[1]
               for l in out.splitlines() if '"idProduct" = ' in l)


if in_bootloader():
    print("Bootloader already present.")
    sys.exit(0)

if ("4617", "51905") in usb_ids():  # 1209:CAC1 stock firmware
    import serial
    for port in glob.glob("/dev/cu.usbmodem*"):
        print(f"Stock firmware found: 1200-baud touch on {port}")
        try:
            # ch55xduino jumps to the bootloader when DTR drops while the port is at
            # 1200 baud; pyserial's plain open/close does not reliably drop DTR on macOS.
            s = serial.Serial()
            s.port, s.baudrate, s.dtr = port, 1200, True
            s.open(); time.sleep(0.2)
            s.dtr = False; time.sleep(0.2)
            s.close()
        except Exception as e:
            print(f"  ({e})")
else:
    print("Put the board into the bootloader now: hold key 4 for 3 s "
          "(LEDs turn orange), or hold key 1 while plugging it in.")

for _ in range(600):
    if in_bootloader():
        print("Bootloader detected.")
        time.sleep(0.5)
        sys.exit(0)
    time.sleep(0.1)
print("Bootloader did not appear (check for a macOS 'Allow accessory' prompt).")
sys.exit(1)
