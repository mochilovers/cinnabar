#namespace test;

init() {
    level.x = 5;
    x = 1;
    y = x + 2;
    self thread watch(y, "hi");
    iprintln(&"MENU_TEST");
    h = #"some_hash";
    s = s"script_hash";
    foreach (k, v in level.things) {
        v notify("go", k);
    }
    self endon("death", "disconnect");
    wait 0.5;
    waitframe();
    if (isdefined(self.z) && x > 0) {
        x++;
    } else {
        x--;
    }
}

watch(a, b) {
    self waittill("spawned", who);
    return a + who;
}
