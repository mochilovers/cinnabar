#include scripts\mp\helper;

main()
{
    helper_two();
    x = helper_one(3);
    y = scripts\mp\helper::helper_one(4);
    scripts\mp\helper::helper_two();
    thread scripts\mp\helper::helper_two();
    self thread helper_one(1);
    f = ::local_fn;
    g = scripts\mp\helper::helper_one;
    h = ::iprintln;
    m = ::setorigin;
    [[ f ]]();
    [[ f ]](1, 2);
    thread [[ f ]](3);
    childthread [[ f ]]();
    self [[ f ]](1);
    self thread [[ f ]]();
    call [[ h ]]("x");
    self call [[ m ]]((0, 0, 0));
    level.cb = ::local_fn;
    [[ level.cb ]]();
    self setorigin((1, 2, 3));
    self.origin = (0, 0, 0);
    ent = getent("x", "targetname");
    ent delete();
    ent2 = spawnstruct();
    ent2.health = 100;
    v = isplayer(self);
    w = getdvarint("scr_x");
    level notify("event");
    level notify("event", 1, "two");
    self waittillmatch("anim", "end");
    self waittill("trigger");
    wait randomfloat(1);
    a = max(1, 2);
    b = istrue(level.flag);
    self.x = a.size;
    local_fn(1, 2, 3, 4, 5, 6, 7);
    many = strtok("a b c", " ");
}

local_fn(a, b, c, d, e, f, g)
{
    return [[ level.cb ]]();
}
