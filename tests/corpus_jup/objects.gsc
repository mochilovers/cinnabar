// values: arrays and structs, fields and sizes, vectors, function references and
// pointer calls, the ternary, ?? and ?., is, array unpacking, bit operators
#namespace custom_objects;

make_spawns()
{
    spawns = [];
    spawns[spawns.size] = (100, 200, 0);
    spawns[spawns.size] = (-512.5, 64, 8);
    spawns[spawns.size] = (0, 0, 1);
    named = ["alpha": (1, 0, 0), "bravo": (0, 1, 0)];
    level.custom_spawns = spawns;
    level.custom_named = named;
    return spawns.size;
}

make_config()
{
    config = {#name: "custom", #version: 3, #enabled: true};
    config.limit = 12;
    config.list = [1, 2, 3,];
    level.custom_config = config;
    return config;
}

pick(list, index)
{
    item = list[index] ?? list[0];
    label = isdefined(item) ? "set" : "unset";
    count = level.custom_config?.limit;
    if (item is undefined)
        return undefined;
    if (count is defined && label is not undefined)
        return item;
    if (item is int)
        return item * 2;
    if (item is vector)
        return item[0];
    if (item is false)
        return 0;
    return item;
}

callbacks()
{
    level.custom_callbacks = [];
    level.custom_callbacks["spawn"] = &on_spawn_callback;
    level.custom_callbacks["death"] = &custom_objects::on_death_callback;
    func = level.custom_callbacks["spawn"];
    [[ func ]](1, 2);
    self [[ func ]](3, 4);
    self thread [[ level.custom_callbacks["death"] ]]("thread");
    result = [[ func ]](5, 6);
    return result;
}

on_spawn_callback(a, b)
{
    return a + b;
}

on_death_callback(reason)
{
    level.custom_last_death = reason;
}

unpack()
{
    [x, y, z] = self getorigin();
    level.custom_height = z;
    return x * y;
}

vectors(scale)
{
    up = (0, 0, 1);
    down = (0, 0, -1);
    mixed = (scale, scale * 2, 0.25);
    return up + down + mixed;
}

bits(flags)
{
    flags |= 1;
    flags &= 0xFF;
    flags ^= 0b101;
    flags = flags << 2;
    flags >>= 1;
    return ~flags;
}
