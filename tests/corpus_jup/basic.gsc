// the everyday parts of a script: functions, locals, calls of every kind, threads,
// notify and waittill
#using scripts\engine\utility;
#using scripts\mp\utility\player;

#namespace custom_basic;

autoexec init()
{
    level.custom_round = 0;
    level.custom_scores = [];
    level thread watch_connections();
    level thread round_timer(30);
}

watch_connections()
{
    level endon("game_ended");
    for (;;)
    {
        level waittill("connected", player);
        player thread on_player_connect();
        level notify("custom_connected", player);
    }
}

on_player_connect()
{
    self endon("disconnect");
    self.custom_kills = 0;
    self.custom_streak = 0;
    for (;;)
    {
        self waittill("spawned_player");
        self thread on_player_spawned();
        waitframe();
    }
}

on_player_spawned()
{
    self endon("death");
    self endon("disconnect");
    health = self.maxhealth;
    if (!isdefined(health))
    {
        health = 100;
    }
    self.health = health;
    self iprintlnbold("welcome " + self.name);
    origin = self getorigin();
    angles = self getplayerangles();
    self setorigin(origin + (0, 0, 16));
    self setplayerangles(angles);
    scripts\mp\utility\player::_freezecontrols(0);
    utility::flag_set("custom_spawned");
    self thread watch_kills();
}

watch_kills()
{
    self endon("death");
    while (true)
    {
        self waittill("killed_enemy", victim, weapon);
        self.custom_kills++;
        self.custom_streak += 1;
        if (self.custom_streak >= 5)
        {
            self notify("custom_streak", self.custom_streak);
            self.custom_streak = 0;
        }
        add_score(self, 10 * self.custom_kills);
    }
}

add_score(player, amount)
{
    key = player getentitynumber();
    if (!isdefined(level.custom_scores[key]))
        level.custom_scores[key] = 0;
    level.custom_scores[key] = level.custom_scores[key] + amount;
    return level.custom_scores[key];
}

round_timer(seconds)
{
    level endon("game_ended");
    remaining = seconds;
    while (remaining > 0)
    {
        wait 1;
        remaining--;
        setdvar("custom_remaining", remaining);
    }
    level.custom_round++;
    level notify("custom_round_over", level.custom_round);
    level childthread round_timer(seconds);
}
