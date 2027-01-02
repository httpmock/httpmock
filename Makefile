.PHONY: setup
setup:
	cargo install cargo-audit
	cargo install --locked cargo-deny
	cargo install cargo-llvm-cov
	cargo install cargo-hack

# Full feature power set against a real standalone server container.
.PHONY: test-full
test-full:
	docker compose up -d
	HTTPMOCK_TESTS_DISABLE_SIMULATED_STANDALONE_SERVER=1 cargo hack test --feature-powerset --exclude-features https

# Every feature alone and every feature pair, using the in-process simulated
# standalone server. Mirrors the CI feature-matrix workflow; cargo-hack skips
# combinations that are equivalent under feature implications.
.PHONY: test-matrix
test-matrix:
	cargo hack test --feature-powerset --depth 2

.PHONY: check
check:
	cargo fmt --check
	cargo clippy
	cargo audit
	cargo deny check

# Same feature set as the coverage job in CI.
.PHONY: coverage
coverage:
	cargo llvm-cov --features standalone --html

.PHONY: clean-coverage
clean-coverage:
	cargo llvm-cov clean --workspace

.PHONY: clean
clean:
	cargo clean

.PHONY: certs
certs:
	rm -rf certs
	mkdir certs
	cd certs && openssl genrsa -out ca.key 2048
	cd certs && openssl req -x509 -new -nodes -key ca.key -sha256 -days 36525 -out ca.pem -subj "/CN=httpmock"

.PHONY: docker
docker:
	docker-compose build --no-cache
	docker-compose up

.PHONY: docs
docs:
	cd docs/website && npm install && npm run build

.PHONY: fmt
fmt:
	cargo fmt
	cargo fix --allow-dirty