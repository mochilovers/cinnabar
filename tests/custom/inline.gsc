#ifdef MYMOD
#if LIMIT > 1
#inline scripts\deep;
#endif
#inline scripts\words;
#else
#inline scripts\none;
#endif

main()
{
#if DEEPER == 5
    x = DEEP;
    x = LAST;
#else
    x = "wrong";
#endif
    x = WORDS;
}
