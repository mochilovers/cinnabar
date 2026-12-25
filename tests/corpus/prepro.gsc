#inline common;

#define LOCAL 3
#ifdef LOCAL
#define MODE 1
#else
#define MODE 2
#endif

#if MODE == 1 && defined(LOCAL)
level_value()
{
    return SQUARE(LOCAL) + MAX_PLAYERS;
}
#endif

main()
{
    x = level_value();
    y = NAME_OF(hello world);
    GLUE(foo) = 2;
    line = __LINE__;
    file = __FILE__;
#if 0
    this is not code
#endif
}
