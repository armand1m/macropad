"""Tests for the bootloader detection in enter_bootloader.py.
    python3 -m unittest discover -s tools
"""
import unittest

from enter_bootloader import bootloader_present, product_ids, product_names

# Trimmed `ioreg -p IOUSB -l -w0` output. Regression: while macOS was deciding whether
# to allow the bootloader as a new accessory, ioreg listed it with no idVendor, and a
# detector that wanted 0x4348:0x55e0 missed its whole 10-second window.
BOOTLOADER_NO_VENDOR = '''
+-o USB Module@00110000  <class IOUSBHostDevice>
    {
      "idProduct" = 21984
      "kUSBProductString" = "USB Module"
    }
'''

BOOTLOADER_FULL = '''
+-o USB Module@00110000  <class IOUSBHostDevice>
    {
      "idProduct" = 21984
      "idVendor" = 17224
    }
'''

ENGINE_FIRMWARE = '''
+-o Push-4@00110000  <class IOUSBHostDevice>
    {
      "idProduct" = 1
      "USB Product Name" = "Push-4"
      "idVendor" = 4617
    }
'''


class Detection(unittest.TestCase):
    def test_bootloader_found_without_vendor_id(self):
        self.assertTrue(bootloader_present(BOOTLOADER_NO_VENDOR))

    def test_bootloader_found_with_vendor_id(self):
        self.assertTrue(bootloader_present(BOOTLOADER_FULL))

    def test_engine_firmware_is_not_the_bootloader(self):
        self.assertFalse(bootloader_present(ENGINE_FIRMWARE))
        self.assertEqual(product_ids(ENGINE_FIRMWARE), {"1"})
        self.assertIn("Push-4", product_names(ENGINE_FIRMWARE))

    def test_nothing_connected(self):
        self.assertFalse(bootloader_present(""))


if __name__ == "__main__":
    unittest.main()
