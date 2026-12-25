f(a, b) {
    c = a ?? b;
    if (a is false) c = 1;

    if (a is true) c = 3;
    if (a is int) c = 4;
    if (a === b) c = 5;

    d = (1, 2, 3);
    e = a ? b : c;
    level.v = c ?? 0;
    return d;
}
