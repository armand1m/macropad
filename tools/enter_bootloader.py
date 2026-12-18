"""Get the Push-4 into the CH552 USB bootloader (4348:55e0) before flashing.

- Engine firmware (1209:0001, "Push-4"): `push4 bootloader` asks it over USB.
- Old layered firmware (1209:0001, "Push-4 Layers"): hold key 4 for 3 seconds.
- Stock MIDI firmware (1209:CAC1): a 1200-baud "touch" on its serial port.
- Anything else: hold key 1 while plugging the board in.
Waits up to 60 s for the bootloader to appear.
"""
import glob, os, subprocess, sys, time

BOOT_PID = "21984"      # 0x55e0, as ioreg prints it (decimal)
STOCK_PID = "51905"     # 0xcac1: Concept & Code stock MIDI firmware
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")


def product_ids(ioreg_text):
    """Every idProduct in `ioreg -p IOUSB -l` output.

    Match on the product ID alone: while macOS is still deciding whether to allow a
    new accessory, ioreg can omit or zero its idVendor (seen with the bootloader).
    """
    return {l.split("=", 1)[1].strip() for l in ioreg_text.splitlines() if '"idProduct" = ' in l}


def product_names(ioreg_text):
    return {l.split("=", 1)[1].strip().strip('"')
            for l in ioreg_text.splitlines() if '"USB Product Name" = ' in l}


def bootloader_present(ioreg_text):
    return BOOT_PID in product_ids(ioreg_text)


def ioreg():
    return subprocess.run(["ioreg", "-p", "IOUSB", "-l", "-w0"],
                          capture_output=True, text=True).stdout


def touch_1200(port):
    import serial
    # ch55xduino jumps to the bootloader when DTR drops while the port is at 1200 baud;
    # pyserial's plain open/close does not reliably drop DTR on macOS.
    s = serial.Serial()
    s.port, s.baudrate, s.dtr = port, 1200, True
    s.open(); time.sleep(0.2)
    s.dtr = False; time.sleep(0.2)
    s.close()


def main():
    text = ioreg()
    if bootloader_present(text):
        print("Bootloader already present.")
        return 0

    if "Push-4" in product_names(text):
        print("Engine firmware found: asking it to reboot into the bootloader.")
        subprocess.run(["cargo", "run", "-q", "-p", "p4-cli", "--", "bootloader"], cwd=ROOT)
    elif STOCK_PID in product_ids(text):
        for port in glob.glob("/dev/cu.usbmodem*"):
            print(f"Stock firmware found: 1200-baud touch on {port}")
            try:
                touch_1200(port)
            except Exception as e:
                print(f"  ({e})")
    else:
        print("Put the board into the bootloader now: hold key 4 for 3 s "
              "(LEDs turn orange), or hold key 1 while plugging it in.")

    for _ in range(600):
        if bootloader_present(ioreg()):
            print("Bootloader detected.")
            time.sleep(0.5)
            return 0
        time.sleep(0.1)
    print("Bootloader did not appear (check for a macOS 'Allow accessory' prompt).")
    return 1


if __name__ == "__main__":
    sys.exit(main())
