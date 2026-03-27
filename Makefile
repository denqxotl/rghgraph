BIN := rghgraph
PREFIX ?= /usr/local
DESTDIR ?=
BINDIR := $(DESTDIR)$(PREFIX)/bin
CARGO ?= cargo
INSTALL ?= install

.PHONY: build install uninstall

build:
	$(CARGO) build --release

install: build
	$(INSTALL) -d $(BINDIR)
	$(INSTALL) -m 755 target/release/$(BIN) $(BINDIR)/$(BIN)

uninstall:
	rm -f $(BINDIR)/$(BIN)
