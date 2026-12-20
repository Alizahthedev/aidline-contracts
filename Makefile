.PHONY: build test fmt lint clean bindings wasm-hash hash

WASM := target/wasm32v1-none/release/aidline.wasm
# Stellar deploy fees and load costs scale with WASM byte size; keep the
# release binary under 200 KB (204800 bytes).
WASM_SIZE_BUDGET := 204800

build:
	stellar contract build
	@if command -v wasm-opt >/dev/null 2>&1; then \
		wasm-opt -Oz -o $(WASM) $(WASM) && echo "wasm-opt -Oz applied to $(WASM)"; \
	else \
		echo "wasm-opt not found; skipping post-build optimization"; \
	fi
	@size=$$(wc -c < $(WASM)); \
	echo "$(WASM): $$size bytes (budget $(WASM_SIZE_BUDGET))"; \
	if [ $$size -ge $(WASM_SIZE_BUDGET) ]; then \
		echo "error: $(WASM) ($$size bytes) exceeds the 200 KB budget" >&2; \
		exit 1; \
	fi

test:
	cargo test

fmt:
	cargo fmt --all
	cd fuzz && cargo fmt --all

lint:
	cargo clippy --all-targets -- -D warnings
	cd fuzz && cargo clippy --all-targets -- -D warnings

clean:
	cargo clean

wasm-hash:
	./scripts/wasm-hash.sh

hash:
	sha256sum target/wasm32v1-none/release/aidline.wasm

bindings: build
	stellar contract bindings typescript --wasm target/wasm32v1-none/release/aidline.wasm --output-dir packages/aidline-bindings --overwrite
