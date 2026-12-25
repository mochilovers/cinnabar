main(mode)
{
    switch (mode)
    {
    case 0:
        x = 1;
        break;
    case 1:
    case 2:
        x = 2;
    case 3:
        iprintln("three");
        break;
    case -5:
        return;
    default:
        x = 0;
        break;
    }
    name = "dm";
    switch (name)
    {
    case "dm":
        iprintln("deathmatch");
        break;
    case "war":
        iprintln("tdm");
        break;
    }
    switch (mode)
    {
    default:
        y = 1;
        break;
    case 7:
        y = 2;
    }
    return mode;
}
