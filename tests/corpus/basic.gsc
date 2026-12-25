main()
{
    level.x = 1;
    level.name = "cinnabar";
    foo(1, "a");
    thread worker();
    level thread worker();
    self childthread worker();
    x = bar();
    iprintln(x);
    iprintlnbold("hi", 2);
}

foo(a, b)
{
    iprintln(a + b);
    return a;
}

bar()
{
    return 5;
}

worker()
{
    self endon("death");
    level endon("game_ended");
    for (;;)
    {
        self waittill("spawned_player", who, why);
        if (!isdefined(who))
            continue;
        iprintln(who);
        wait 0.05;
    }
}
