sum(list, start = 10)
{
    total = start;
    foreach (key, value in list)
    {
        if (value === 0)
        {
            continue;
        }
        total += value;
        list[key] = total;
    }
    [first, second] = pair(total);
    switch (first)
    {
        case 1:
            total = second;
            break;
        case "two":
            total = 2;
            break;
        default:
            total = isdefined(second) ? second : 0;
    }
    self.total = total;
    return total;
}

pair(value)
{
    box = spawnstruct();
    box.value = value;
    box.list = [ "a": 1, "b": 2 ];
    made = {#name: "box", #size: box.list.size};
    println("made " + made.name);
    return array(value, box.value);
}

flat(...)
{
    if (varargcount > 1)
    {
        return pair(flat_args(vararg, varargcount));
    }
    return &pair;
}
