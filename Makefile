# See CONTRACTS.md in the repository core, chapter 2.
PREFIX ?= /usr
CARGO ?= cargo
BUILD = build
TARGET = $(or $(CARGO_TARGET_DIR),target)
PROGRAMS = hale-install hale-installer

.PHONY: build check install clean pictures

build:
	$(CARGO) build --release --locked --workspace
	mkdir -p $(BUILD)
	cp $(addprefix $(TARGET)/release/,$(PROGRAMS)) $(BUILD)/

check:
	$(CARGO) fmt --all --check
	$(CARGO) clippy --locked --workspace --all-targets -- -D warnings
	$(CARGO) test --locked --workspace

# Every page in both languages and four sizes, for looking at: build/pictures.
pictures:
	HALE_UI_ALL=1 HALE_UI_OUT=$(CURDIR)/$(BUILD)/pictures $(CARGO) test --locked -p hale-installer --test pictures

# Everything is for the installation medium; the installed system gets nothing from here.
install:
	install -Dm0755 -t $(DESTDIR)$(PREFIX)/libexec/hale $(addprefix $(BUILD)/,$(PROGRAMS))
	install -Dm0644 -t $(DESTDIR)$(PREFIX)/lib/systemd/system crates/hale-installer/data/hale-installer.service
	install -Dm0644 -t $(DESTDIR)$(PREFIX)/share/hale data/apps.json

clean:
	rm -rf $(BUILD) target
