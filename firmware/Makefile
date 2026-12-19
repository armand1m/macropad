# Push-4 engine firmware (CH552G) - build with SDCC, flash with `push4 flash-firmware`
#
#   make            build build/push4.bin
#   make flash      reboot the board into its bootloader, write and verify (keeps saved configs)
#   make clean

F_CPU      = 16000000
CODE_SIZE  = 0x3000      # 12 KB: code must stay below the config slots (STORE_FLASH_BASE)
XRAM_SIZE  = 0x0300      # 0x0100-0x03FF
XRAM_LOC   = 0x0100      # 0x0000-0x00FF reserved for USB endpoint buffers

SRC_DIR    = src
BUILD_DIR  = build
TARGET     = push4

CC         = sdcc
# --Werror: the build is warning-free, so any warning is new and worth a look.
CFLAGS     = -mmcs51 --model-small --no-xinit-opt --Werror -DF_CPU=$(F_CPU) -I$(SRC_DIR)
LFLAGS     = --code-size $(CODE_SIZE) --xram-size $(XRAM_SIZE) --xram-loc $(XRAM_LOC)

# main.c must be linked first (it holds the interrupt vector)
SOURCES    = $(SRC_DIR)/main.c $(filter-out $(SRC_DIR)/main.c,$(wildcard $(SRC_DIR)/*.c))
RELS       = $(patsubst $(SRC_DIR)/%.c,$(BUILD_DIR)/%.rel,$(SOURCES))
HEADERS    = $(wildcard $(SRC_DIR)/*.h)


.PHONY: check all flash clean size test

all: $(BUILD_DIR)/$(TARGET).bin size

# Code reached from the USB interrupt must not share SDCC's overlay segment with the
# main loop: an interrupt landing inside an engine function would overwrite its locals.
# proto.c marks just its two ISR functions with `#pragma nooverlay`.
ISR_OBJS   = $(BUILD_DIR)/usb_handler.rel $(BUILD_DIR)/usb_hid.rel
$(ISR_OBJS): EXTRA_CFLAGS = --nooverlay

$(BUILD_DIR)/%.rel: $(SRC_DIR)/%.c $(HEADERS) | $(BUILD_DIR)
	$(CC) -c $(CFLAGS) $(EXTRA_CFLAGS) -o $@ $<

$(BUILD_DIR)/$(TARGET).ihx: $(RELS)
	$(CC) $(CFLAGS) $(LFLAGS) -o $@ $(RELS)

$(BUILD_DIR)/$(TARGET).bin: $(BUILD_DIR)/$(TARGET).ihx
	makebin -p $< $@

size: $(BUILD_DIR)/$(TARGET).bin
	@echo "Firmware size: $$(wc -c < $<) / $$(( $(CODE_SIZE) )) bytes"

$(BUILD_DIR):
	mkdir -p $@

flash: $(BUILD_DIR)/$(TARGET).bin
	cargo run -q -p p4-cli -- flash-firmware $<

clean:
	rm -rf $(BUILD_DIR)

# Host test of the portable engine against the built-in default config
test: $(BUILD_DIR)
	cc -std=c99 -Wall -Wextra -Wpedantic -Wshadow -Werror -O1 -I$(SRC_DIR) -o $(BUILD_DIR)/engine_test \
	   test/engine_test.c test/demo_blob.c $(SRC_DIR)/engine.c $(SRC_DIR)/default_blob.c
	$(BUILD_DIR)/engine_test

# Checks on the built firmware: interrupt safety, startup and bootloader jump in the
# s51 simulator, stack and size budgets. See test/check_firmware.py.
check: $(BUILD_DIR)/$(TARGET).bin
	python3 -I test/check_firmware.py $(BUILD_DIR)
