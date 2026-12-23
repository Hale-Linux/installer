# See CONTRACTS.md in the repository core, chapter 2.
PREFIX ?= /usr
CARGO ?= cargo
BUILD = build

.PHONY: build check install clean

build:
	$(CARGO) build --release --locked --workspace
	mkdir -p $(BUILD)
	cp target/release/hale-install $(BUILD)/

check:
	$(CARGO) fmt --all --check
	$(CARGO) clippy --locked --workspace --all-targets -- -D warnings
	$(CARGO) test --locked --workspace

install:
	install -Dm0755 $(BUILD)/hale-install $(DESTDIR)$(PREFIX)/libexec/hale/hale-install
	install -Dm0644 data/apps.json $(DESTDIR)$(PREFIX)/share/hale/apps.json

clean:
	rm -rf $(BUILD) target
