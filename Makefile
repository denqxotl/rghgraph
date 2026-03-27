BIN ?= rghgraph
PREFIX ?= /usr/local
DESTDIR ?=
BINDIR ?= $(PREFIX)/bin

CARGO ?= cargo
INSTALL ?= install
RM ?= rm -f

BUILD_DIR ?= target/release
TARGET ?= $(BUILD_DIR)/$(BIN)

.PHONY: all build install uninstall clean check test fmt lint help

all: build

build:
	$(CARGO) build --release

install: build
	$(INSTALL) -d "$(DESTDIR)$(BINDIR)"
	$(INSTALL) -m 755 "$(TARGET)" "$(DESTDIR)$(BINDIR)/$(BIN)"

uninstall:
	$(RM) "$(DESTDIR)$(BINDIR)/$(BIN)"

clean:
	$(CARGO) clean

check:
	$(CARGO) check

test:
	$(CARGO) test

fmt:
	$(CARGO) fmt

lint:
	$(CARGO) clippy --all-targets --all-features -- -D warnings

help:
	@printf '%s\n' \
		'Available targets:' \
		'  all        Build a fresh release binary (default)' \
		'  build      Build a fresh release binary' \
		'  install    Build and install the release binary into $(DESTDIR)$(BINDIR)' \
		'  uninstall  Remove the installed binary from $(DESTDIR)$(BINDIR)' \
		'  clean      Remove build artifacts' \
		'  check      Run cargo check' \
		'  test       Run cargo test' \
		'  fmt        Run cargo fmt' \
		'  lint       Run cargo clippy with warnings denied' \
		'  help       Show this help message'
