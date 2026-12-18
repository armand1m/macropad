# Everything that can be checked without the board.
#   make test      Rust crates (language, format, flasher), C engine on the host, built firmware
.PHONY: test
test:
	cargo test --workspace --quiet
	$(MAKE) -C firmware all test check
