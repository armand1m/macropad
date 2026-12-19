# Everything that can be checked without the board.
#   make check     lint + test: run before every commit
#   make test      Rust crates (language, format, flasher, simulator, updater), release tooling,
#                  C engine on the host, built firmware (s51 simulator, interrupt safety, budgets)
#   make lint      formatting and lints, without changing files
#   make fmt       apply the formatters
#
# clang-format and ruff run through uvx (https://docs.astral.sh/uv/), pinned below, so
# nothing needs installing globally and everyone formats with the same versions.

CLANG_FORMAT = uvx -q --from 'clang-format==21.1.8' clang-format
RUFF         = uvx -q 'ruff==0.17.8'

# The C we wrote. The vendored CH55x files (usb_*, neo, delay, gpio, system, ch554.h)
# keep upstream's formatting, and the generated blob files are written by gen-header.
C_SOURCES = $(addprefix firmware/src/,engine.c engine.h main.c proto.c proto.h store.c \
              store.h config.h hal.h port.h) firmware/test/engine_test.c
PY_SOURCES = $(shell git ls-files '*.py')

.PHONY: check test lint fmt
check: lint test

test:
	cargo test --workspace --quiet
	python3 -m unittest discover -s tools -p 'test_*.py'
	$(MAKE) -C firmware all test check

lint:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --quiet -- -D warnings
	$(CLANG_FORMAT) --dry-run -Werror $(C_SOURCES)
	$(RUFF) check $(PY_SOURCES)
	$(RUFF) format --check $(PY_SOURCES)

fmt:
	cargo fmt --all
	$(CLANG_FORMAT) -i $(C_SOURCES)
	$(RUFF) check --fix $(PY_SOURCES)
	$(RUFF) format $(PY_SOURCES)
