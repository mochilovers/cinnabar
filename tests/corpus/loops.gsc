main()
{
    arr = [];
    arr[0] = 1;
    arr[arr.size] = 2;
    arr["key"] = "value";
    foreach (v in arr)
    {
        iprintln(v);
    }
    foreach (k, v in arr)
    {
        if (k == "key")
            continue;
        iprintln(k + v);
    }
    players = getentarray("player", "classname");
    foreach (player in players)
    {
        foreach (other in players)
        {
            if (player == other)
                break;
            dist = distance(player.origin, other.origin);
        }
    }
    list = [1, 2, 3];
    list2 = [, 4];
    keys = getarraykeys(list);
    first = list[0];
    level.arr = [];
    level.arr["x"] = [];
    level.arr["x"][0] = 5;
    self.data[3] = undefined;
    level.arr = undefined;
    game["state"] = "playing";
    s = game["state"];
}
