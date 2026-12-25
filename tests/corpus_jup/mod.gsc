// a whole mod as cengine loads one: points for damage, a shop of dvars and items,
// namespace and path calls into the game's scripts, builtins throughout
#using scripts\engine\utility;
#using scripts\common\utility;
#using scripts\mp\utility\player;
#using scripts\mp\utility\game;

#namespace custom_mod;

autoexec main()
{
    if (getdvarint("custom_mod_enabled", 1) == 0)
        return;
    level.custom_mod = spawnstruct();
    level.custom_mod.points = [];
    level.custom_mod.prices = ["ammo": 250, "armor": 500, "uav": 1000];
    level.custom_mod.version = "1.0";
    level thread on_connect();
    level thread announce_loop();
}

on_connect()
{
    level endon("game_ended");
    for (;;)
    {
        level waittill("connected", player);
        if (!isplayer(player))
            continue;
        if (player is_bot())
            continue;
        player.custom_points = 0;
        player thread on_spawn();
        player thread watch_buy();
    }
}

is_bot()
{
    return isdefined(self.pers) && istrue(self.pers["isBot"]);
}

on_spawn()
{
    self endon("disconnect");
    for (;;)
    {
        self waittill("spawned_player");
        self.custom_points = self.custom_points + 100;
        self thread show_points();
        self thread watch_damage();
    }
}

show_points()
{
    self endon("death");
    self endon("disconnect");
    while (isalive(self))
    {
        self iprintln(&"CUSTOM_POINTS", self.custom_points);
        wait 5;
    }
}

watch_damage()
{
    self endon("death");
    for (;;)
    {
        self waittill("damage", amount, attacker, direction, point, type);
        if (!isdefined(attacker) || attacker == self)
            continue;
        if (isplayer(attacker))
        {
            attacker.custom_points += int(amount / 2);
            attacker notify("custom_points_changed");
        }
    }
}

watch_buy()
{
    self endon("disconnect");
    for (;;)
    {
        self waittill("custom_buy", item);
        price = level.custom_mod.prices[item];
        if (!isdefined(price))
        {
            self iprintlnbold("unknown item " + item);
            continue;
        }
        if (self.custom_points < price)
        {
            self iprintlnbold("not enough points");
            continue;
        }
        self.custom_points -= price;
        switch (item)
        {
        case "ammo":
            self givemaxammo(self getcurrentweapon());
            break;
        case "armor":
            self thread give_armor(100);
            break;
        case "uav":
            scripts\mp\utility\game::giveuav(self);
            break;
        }
        level.custom_mod.points[self getentitynumber()] = self.custom_points;
    }
}

give_armor(amount)
{
    self endon("death");
    self.armorhealth = amount;
    while (self.armorhealth > 0)
    {
        self waittill("armor_damaged", taken);
        self.armorhealth -= taken;
    }
    self notify("custom_armor_broken");
}

announce_loop()
{
    level endon("game_ended");
    messages = ["custom mod " + level.custom_mod.version, "buy with your points", "good luck"];
    index = 0;
    for (;;)
    {
        foreach (player in level.players)
        {
            if (isdefined(player))
                player iprintln(messages[index]);
        }
        index = (index + 1) % messages.size;
        wait 30;
    }
}
