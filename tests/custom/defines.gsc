#include scripts\limits;

#inline scripts\words;

main()
{
    x = LIMIT;
    x = WORD( some words );
    limits( x );
#ifdef MYMOD
    x = MYMOD;
#endif
#if LIMIT > 2 && defined( MYMOD )
    x = NAME;
#else
    x = "none";
#endif
#if LIMIT > 2
    x = "first";
#elif LIMIT > 1
    x = "second";
#elifdef MYMOD
    x = "third";
#else
    x = "last";
#endif
#if LIMIT > 3
    x = "first";
#elif LIMIT > 2
    x = "second";
#elifndef OTHERMOD
    x = "third";
#endif
    x = ONE( 7 ) EMPTY;
#ifdef IW5
    x = "iw5";
#elifdef IW6
    x = "iw6";
#elifdef IW7
    x = "iw7";
#elifdef IW8
    x = "iw8";
#elifdef IW9
    x = "iw9";
#elifdef S1
    x = "s1";
#elifdef S2
    x = "s2";
#elifdef S4
    x = "s4";
#elifdef H1
    x = "h1";
#elifdef H2
    x = "h2";
#endif
    x = __LINE__;
    x = WORDS;
}
