// Build with -rdynamic so the fixture exposes a known ELF dynamic symbol.
#include <stdio.h>
#include <stdint.h>
#include <inttypes.h>

int CreateInterface(void);

int main(void) {
    printf("%" PRIxPTR "\n", (uintptr_t)&CreateInterface);
    fflush(stdout);
    // The parent holds stdin open until it has inspected our mappings.
    return getchar() == EOF ? 0 : 1;
}
