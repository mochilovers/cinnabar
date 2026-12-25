/#
dev_only()
{
    iprintln("dev");
}
#/

main()
{
    a = 1;
    /#
    b = a + 1;
    iprintln(b);
    dev_only();
    #/
    /# #/
    tuple();
}

tuple()
{
    [x, y] = get_pair();
    [arr[0], level.v, z] = get_pair();
    return x + y;
}

get_pair()
{
    return [1, 2];
}
