main(p1, p2)
{
    if (p1)
    {
        a = 1;
        b = 2;
    }
    else
    {
        b = 3;
        c = 4;
    }
    iprintln(b);
    for (i = 0; i < 3; i++)
    {
        t = i;
        if (t)
            continue;
        u = t;
    }
    foreach (k, v in p2)
    {
        w = v;
        switch (k)
        {
        case 1:
            q = 1;
            break;
        default:
            q = 2;
            break;
        }
        iprintln(q);
    }
    while (true)
    {
        n = 1;
        if (n)
            break;
    }
    iprintln(n);
    do
    {
        m = 2;
    }
    while (m < 1);
    self waittill("x", r, s);
    iprintln(r + s);
    return p1 + p2;
}
