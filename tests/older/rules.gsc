// gsc-tool main's own rules for the older games, one function each

sqr8 = 8 * 8;
half = 1 / 2;
neg = -sqr8;

/#
dev_only()
{
    level.dev_only = 1;
}
#/

mixed( a )
{
    switch ( a )
    {
        case 3:
            return 1;
        case "x":
            return 2;
        case 9:
            return 3;
        case -4:
            return 4;
        case "y":
        case 12:
            return 5;
        default:
            return 6;
    }
}

ints( a )
{
    switch ( a )
    {
        case 1:
        case 7:
        case 2:
        case 1000:
        case -1:
            b = a;
            break;
        default:
            b = 0;
    }

    return b;
}

after_abort( list )
{
    foreach ( item in list )
    {
        if ( isdefined( item ) )
        {
            return item;
            break;
        }

        continue;
        continue;
    }

    return undefined;
}

twice( a, a )
{
    return a;
}

nested()
{
    grid[1][2] = 3;
    return grid;
}

constant_array()
{
    return sqr8[0];
}

conditions()
{
    while ( 4294967295 )
        wait 1;

    for ( ;; )
        wait 1;
}

folded()
{
    a = sqr8 + 1;
    b = half * 4;
    c = -( 3 );
    d = 7 % 0;
    e = 1 << 70;
    f = ( sqr8, neg, 1 / 4 );
    g = 2.5 * 2;
    h = ( 1, 2, 3 ) * 2;
    i = 10 - 3 - 2;
    j = neg / 3;
    k = 0x10 | 3 ^ 1 & 7;
    l = ( half, -0.5, 2 );
    return a + b + c + d + e + i + j + k;
}

fallthrough( a )
{
    switch ( a )
    {
        case 1:
            x = 1;
            break;
        default:
            y = 2;
    }

    z = 3;
    return z;
}

dev_last( a )
{
    if ( a )
    {
        a = 2;
        /# a = 3; #/
    }
    else
    {
        a = 4;
    }

    /# level.a = a; #/
}

wide()
{
    /*// a comment that opens on a slash */
    /*/ one more */
    /@/ and a doc @/
    level.wide = 100000000000;
    level.err = 9999999999;
    level.oct = 0100000;
    level.low = -0100009;
    level.top = 99999999999999999999;
    level.bottom = -99999999999999999999;
}

main()
{
    level thread wide();
    level thread dev_last( 1 );
    level thread fallthrough( 1 );
    level thread folded();
    level thread mixed( 3 );
    level thread ints( 2 );
    level thread after_abort( [] );
    level thread twice( 1, 2 );
    level thread nested();
    level thread constant_array();
    level thread conditions();
}
