main()
{
    self thread f(1);
    self childthread f(1, 2);
    thread f();
    childthread f(1);
    level thread scripts\mp\helper::helper_one(1);
    self childthread scripts\mp\helper::helper_two();
    childthread scripts\mp\helper::helper_two();
    self scripts\mp\helper::helper_two();
    x = self f(2);
    self thread [[ ::f ]](1, 2);
    self childthread [[ ::f ]]();
    self call [[ ::iprintln ]]("x");
}

f(a, b)
{
}
