main()
{
    x = [[ ::helper ]]();
    y = [[[ ::helper ]]()];
    z = [[1, 2]];
    w = [[]];
    v = [[ ::helper ]]()[0];
    level.fns[0] = ::helper;
    [[ level.fns[0] ]]();
    a = level [[ level.fns[0] ]]();
    b = foo(, 1);
    level notify("x", , 2);
    c = (1);
    d = !!x;
    e = 1;
    f = 1 - -1;
    g = a ? b ? 1 : 2 : c ? 3 : 4;
    h = 0;
    h = a || b && c | d ^ e & f == g != h < x > y <= z >= w << 1 >> 2 + 3 - 4 * 5 / 6 % 7;
    size = 3;
    i = size + size.size;
    j = size(1);
    k = "str".size + size;
    if (a) {} else {}
    while (a) { break; }
    for (i = 0; ; i++) { break; }
    for (; i < 2;) { i++; }
    ;;
}

foo(, b)
{
    return b;
}

size(a)
{
    return a;
}

helper()
{
    return [1];
}
