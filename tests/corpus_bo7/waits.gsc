#using scripts\common\utility;

#namespace waits;

autoexec main()
{
    level thread watch();
    level.waits_ready = 1;
}

watch()
{
    self endon("death", "disconnect");
    level endon(#"game_ended");
    for (;;)
    {
        self waittill("damage", amount, attacker);
        if (!isdefined(attacker))
        {
            continue;
        }
        total = amount + 5;
        total += 2;
        attacker notify("hit", self, total);
        self waittill("ready");
        self waittill(#"hash_1a2b3c", what);
        waitframe();
        wait(0.5);
        waittillframeend();
    }
}

event_handler[level_init] on_init(params)
{
    level.count = params.count ?? 3;
}
