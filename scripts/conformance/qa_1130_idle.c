/* A terminal fixture: only the selected synthetic UUID is held open. */
#define _POSIX_C_SOURCE 200809L
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static int mark(const char *name) {
    int fd = open(name, O_CREAT | O_WRONLY, 0600);
    return fd == -1 ? -1 : close(fd);
}

int main(int argc, char **argv) {
    const char *dir = getenv("QA_1130_STATE"), *lock = getenv("QA_1130_LOCK");
    const char *id = getenv("QA_1130_ID");
    if (!dir || !lock || !id || chdir(dir) || !isatty(0) || tcgetpgrp(0) != getpgrp()) return 2;
    if (argc == 1) {
        char input[32];
        if (mark("bare") || !fgets(input, sizeof(input), stdin) || strcmp(input,"select\n")) return 3;
    } else if (argc == 3 && !strcmp(argv[1],"--conversation") && !strcmp(argv[2],id)) {
        if (mark("resumed")) return 4;
    } else {
        mark("other-arguments");
        return 5;
    }
    int fd = open(lock, O_CREAT | O_RDWR, 0600);
    if (fd < 0 || mark("selected")) return 6;
    for (;;) pause();
}
