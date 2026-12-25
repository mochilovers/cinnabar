main()
{
    level.players[0].score = 5;
    s = level.players[0].score;
    level.a.b.c = 1;
    t = level.a.b.c;
    get_obj().field = 3;
    u = get_obj().field;
    self get_obj().field = 4;
    v = self get_obj() get_obj().x;
    anim.speed = 2;
    w = anim.speed;
    game["x"] = 1;
    self.arr[1][2] = 3;
    x = self.arr[1][2];
    obj = spawnstruct();
    obj.list = [];
    obj.list[obj.list.size] = 1;
    obj.count++;
    obj.count--;
    ++level.count;
    level.count += obj.count;
    th = thisthread;
    empty = [];
}

get_obj()
{
    return level;
}
