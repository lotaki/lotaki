.PHONY: fmt clippy build test audit

fmt:
	cargo fmt --all -- --check

clippy:
	CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets --locked -- \
		-D warnings \
		-A clippy::disallowed_macros \
		-A clippy::disallowed_methods
	cargo clippy --workspace --exclude lotaki-test --lib --locked -- \
		-F unsafe_code \
		-F clippy::unwrap_used \
		-F clippy::expect_used \
		-F clippy::panic \
		-F clippy::unreachable \
		-F clippy::todo \
		-F clippy::unimplemented \
		-F clippy::indexing_slicing \
		-F clippy::string_slice \
		-F clippy::arithmetic_side_effects \
		-F clippy::exit \
		-F clippy::disallowed_types \
		-F clippy::disallowed_methods \
		-F clippy::disallowed_macros \
		-D clippy::let_underscore_must_use \
		-D clippy::unused_result_ok

build:
	cargo build --workspace --locked

test:
	cargo test --workspace --locked

audit:
	cargo audit
