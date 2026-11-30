# Build drift.
CC := clang
CFLAGS += -O2 -Wall
SOURCES = $(wildcard src/*.c)

.PHONY: all clean

all: drift

drift: $(SOURCES)
	$(CC) $(CFLAGS) -o $@ $^

clean:
	rm -f drift

ifeq ($(DEBUG),1)
CFLAGS += -g
endif

include extra.mk
