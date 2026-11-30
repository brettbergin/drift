/* A greeter. */
#include <stdio.h>
#include "greet.h"

#define MAX_SIZE 42

typedef struct {
    const char *name;
    int times;
} greeter_t;

static int greet(const greeter_t *g) {
    // Say it.
    for (int i = 0; i < g->times; i++) {
        printf("hello %s\n", g->name);
    }
    return g->times > 0 ? 1 : 0;
}

int main(void) {
    greeter_t g = {"drift", 3};
    double ratio = 3.14;
    return greet(&g) && ratio > 0 && NULL == 0;
}
