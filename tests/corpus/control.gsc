main()
{
    count = 0;
    total = 0;
    for (i = 0; i < 10; i++)
    {
        if (i == 3)
            continue;
        if (i > 7)
            break;
        total += i;
        count++;
    }
    while (count > 0)
    {
        count--;
        if (count % 2)
        {
            inner = count * 2;
            total = total + inner;
        }
        else
        {
            other = count;
            total -= other;
        }
    }
    do
    {
        total = total >> 1;
    }
    while (total > 100);
    while (1)
    {
        if (total)
            break;
        waitframe();
    }
    x = total ? 1 : 2;
    y = (x == 1 && total != 0) || !x;
    z = x & 3 | y ^ 4 << 1;
    z <<= 2;
    z >>= 1;
    z |= 8;
    z &= 15;
    z ^= 1;
    z *= 3;
    z /= 2;
    z %= 7;
    if (x < y && y <= z && z >= x && x > -1)
        z = undefined;
    return total;
}

nested(a)
{
    if (a)
    {
        b = 1;
        if (b)
        {
            c = b + a;
            return c;
        }
        else if (a > 2)
            return b;
    }
    else
    {
        d = 4;
    }
    waittillframeend;
    return a;
}
