#using scripts\core_common\system_shared;
#using scripts\core_common\util_shared;
#using script_1a2b3c4d5e6f7788;

#namespace cinnabar_basics;

function autoexec __init__system__()
{
    system::register( #"cinnabar_basics", &preinit, undefined, &finish );
}

function private preinit()
{
    level.cinnabar = { #ready: true, #count: 0, #name: "basics" };
    level.cinnabar_list = [ 1, 2, 3 ];
    level.cinnabar_map = [ #"one": 1, "two": 2, 3: "three" ];
}

function autoexec( 5 ) late()
{
    level.cinnabar.count = -5;
}

function finish( player, *unused, &list, amount = 3, ... )
{
    foreach ( value in list )
    {
        amount += value;
    }

    foreach ( key, value in vararg )
    {
        if ( key > amount )
        {
            continue;
        }

        amount = max( amount, value );
    }

    return amount;
}

function numbers()
{
    a = 0;
    a = 200;
    a = -200;
    a = 60000;
    a = -60000;
    a = 3000000000;
    a = -3000000000;
    a = 9000000000;
    a = 1.5;
    a = #"named";
    a = #"hash_1234abcd";
    a = "text";
    a = undefined;
    a = !a;
    a = ~5;

    return a;
}

function vectors( x )
{
    a = ( 0, 0, 0 );
    a = ( 1, 0, -1 );
    a = ( 0, 0, 12 );
    a = ( 2.5, -2.5, 0 );
    a = ( -4, 0, 4 );
    a = ( 1.5, 2, 3 );
    a = ( x, 0, x + 1 );
    a = vectorscale( a, 3 );

    return a;
}

function flow( mode )
{
    switch ( mode )
    {
        case 1:
        case 2:
            mode++;
            break;
        case #"three":
            mode = 3;
            break;
        case "four":
            return 4;
        default:
            mode--;
            break;
    }

    for ( i = 0; i < 10; i++ )
    {
        if ( i == mode )
        {
            break;
        }

        mode += i;
    }

    while ( mode > 0 )
    {
        mode -= 2;
    }

    do
    {
        mode *= 2;
    }
    while ( mode < 5 && isdefined( mode ) || mode == 9 );

    return mode > 3 ? "big" : "small";
}
