// control flow: if and else, loops, foreach with and without keys, switch on numbers
// and strings, break and continue, constant conditions, labels and goto
#namespace custom_control;

classify(value)
{
    if (value < 0)
        return "negative";
    else if (value == 0)
        return "zero";
    else if (value < 10)
        return "small";
    return "large";
}

count_up(limit)
{
    total = 0;
    for (i = 0; i < limit; i++)
    {
        if (i % 2 == 0)
            continue;
        if (i > 50)
            break;
        total += i;
    }
    j = limit;
    while (j > 0)
    {
        j -= 3;
        if (j == 7)
            break;
    }
    do
    {
        total--;
    } while (total > 100);
    return total;
}

sum_values(values)
{
    sum = 0;
    foreach (v in values)
        sum += v;
    foreach (k, v in values)
    {
        if (!isdefined(v))
            continue;
        sum += k;
    }
    return sum;
}

weapon_class(name)
{
    switch (name)
    {
    case "iw9_ar_mike4_mp":
    case "iw9_ar_kilo53_mp":
        return "rifle";
    case "iw9_sm_mpapa7_mp":
        return "smg";
    case "iw9_sn_alpha50_mp":
        result = "sniper";
        break;
    default:
        result = "other";
        break;
    }
    return result;
}

rank_name(rank)
{
    switch (rank)
    {
    case 0:
        return "recruit";
    case 1:
        return "private";
    case 2:
    case 3:
        return "corporal";
    }
    return "unknown";
}

constant_paths()
{
    if (1)
        level.custom_always = 1;
    if (0)
        level.custom_never = 1;
    else
        level.custom_else = 1;
    while (0)
        level.custom_never = 2;
    while (true)
    {
        if (isdefined(level.custom_stop))
            break;
        wait 0.1;
    }
    for (;;)
    {
        wait 0.05;
        if (level.custom_always)
            break;
    }
}

retry(times)
{
    tries = 0;
again:
    tries++;
    if (tries < times)
        goto again;
    return tries;
}
