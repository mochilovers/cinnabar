// calls of every shape: local, namespace and path, builtin functions and methods,
// threads and child threads on functions and methods, pointers to each, chains
#using scripts\engine\utility;

#namespace custom_calls;

local_target(a, b, c)
{
    return a;
}

calls()
{
    local_target(1, 2, 3);
    x = local_target("a", "b", "c");
    thread local_target(1);
    childthread local_target(2);
    self thread local_target(3);
    self childthread local_target(4);
    level.custom_x = self local_target(5);
    utility::waittill_any_timeout_1(5, "custom_done");
    scripts\engine\utility::array_thread(level.players, &local_target);
    thread utility::flag_wait("custom_flag");
    self thread scripts\engine\utility::delaythread(1, &local_target);
    ptr = &local_target;
    other = &custom_calls::local_target;
    [[ ptr ]]();
    thread [[ ptr ]](1);
    childthread [[ ptr ]](2);
    self [[ ptr ]](3);
    self thread [[ ptr ]](4);
    self childthread [[ ptr ]](5);
    builtin [[ ptr ]](6);
    self builtin [[ ptr ]](7);
    level.custom_y = [[ other ]](8);
    origin = self getorigin();
    eye = self geteye();
    level.custom_z = distance(origin, eye);
    self setclientomnvar("ui_custom", 1);
    level.custom_chain = getentarray("custom", "targetname")[0];
    level.custom_size = getentarray("custom", "targetname").size;
    return x;
}
