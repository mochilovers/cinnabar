event_handler[gametype_init] main(eventstruct) {
    level.count = 0;
    thread more(1, 2, 3);
}

more(first, ...) {
    n = vararg.size;
    for (i = 0; i < n; i++) {
        level.count += vararg[i];
    }
    return first;
}

autoexec boot() {
    level.boot = flat_args([1, 2], 2);
    switch (level.count) {
        case 1: level.c = "one"; break;
        default: level.c = "many"; break;
    }
}
