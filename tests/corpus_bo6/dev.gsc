f() {
    /# println("dev"); assert(1); #/
    a = [];
    a[a.size] = "x";
    b = spawnstruct();
    b.name = "n";
    c = undefined;
    while (true) {
        if (!isdefined(c)) break;
        wait 1;
    }
    return istrue(b.name);
}
