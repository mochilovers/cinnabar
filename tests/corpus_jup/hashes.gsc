// hashes of every kind, localized strings, anim trees and anims, constants, defines,
// #ifdef and #insert
#insert defs.gsh;
#using_animtree("mp_custom");

#namespace custom_hashes;

#constexpr CUSTOM_LIMIT = 16;
#constexpr CUSTOM_NAME = "custom";

#ifdef _JUP
#define CUSTOM_GAME 3
#endif

hashes()
{
    a = #"custom_hash";
    b = @"scr_custom_enabled";
    c = %"mp_custom_asset";
    d = t"tag_origin";
    e = s"custom_field";
    f = #custom_scr;
    g = &"CUSTOM_LOCALIZED";
    h = #x64"custom";
    level.custom_hashes = [a, b, c, d, e, f, g, h];
}

constants()
{
    limit = CUSTOM_LIMIT;
    name = CUSTOM_NAME;
    if (CUSTOM_LIMIT > 8)
        level.custom_big = limit;
    level.custom_game = CUSTOM_GAME;
    level.custom_insert = CUSTOM_INSERTED;
    return name;
}

anims()
{
    tree = #animtree;
    idle = %custom_idle;
    run = %mp_custom::custom_run;
    other = $mp_other;
    self.custom_anims = [tree, idle, run, other];
}
