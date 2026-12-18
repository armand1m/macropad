# Everything that can be checked without the board.
#   make test      Rust crates, C engine on the host, built firmware, flashing tools
.PHONY: test
test:
	cargo test --workspace --quiet
	$(MAKE) -C firmware all test check
	python3 -m unittest discover -s tools
