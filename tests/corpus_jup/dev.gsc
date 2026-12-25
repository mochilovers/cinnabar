// developer code: blocks inside and around functions, assert and println outside
// them, strings only they use, autoexec order, private functions, defaults, lambdas
#namespace custom_dev;

autoexec(2) late_init()
{
    level.custom_late = 1;
}

autoexec(1) early_init()
{
    level.custom_early = 1;
    /#
    println("custom dev build");
    level.custom_debug = getdvarint("custom_debug", 0);
    #/
    assert(isdefined(level.custom_early));
    assertmsg("custom early init done");
}

private helper(value, scale = 2, offset = 10)
{
    return value * scale + offset;
}

uses_helper()
{
    a = helper(1);
    b = helper(1, 3);
    c = helper(1, 3, 5);
    println("helper " + a + " " + b + " " + c);
    return a + b + c;
}

/#
debug_only()
{
    iprintln("only in developer builds");
    level.custom_debug_count = 0;
}
#/

lambdas()
{
    double = function(x) { return x * 2; };
    level.custom_double = double;
    level.custom_triple = (y) => { return y * 3; };
    return [[ double ]](21);
}
