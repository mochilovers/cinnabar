// what the campaign's vm writes its own way: locals one by one, both sizes, a thread's flags
#using scripts\engine\utility;
#using_animtree("generic_human");
#namespace custom_calls;

autoexec main()
{
    level.custom_done = "started";
    thread watch(1);
    self thread watch(2);
    childthread custom_calls::watch(3);
    scripts\engine\utility::flag_set("custom");
    level.custom_watch = &watch;
    level.custom_idle = %casual_stand_idle;
    level.custom_tree = #animtree;
}

watch(count, name = "none")
{
    level endon("game_ended");
    total = count * 2;
    foreach (player in level.players)
    {
        total += player.score;
        player iprintlnbold(name + total);
    }

    /# println("watched " + total); #/

    self notify("watched", total);
}
