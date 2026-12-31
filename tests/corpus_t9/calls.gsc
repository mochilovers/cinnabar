#using scripts\core_common\util_shared;

#namespace cinnabar_calls;

function event_handler[player_connect] on_connect( info )
{
    self endon( #"death", #"disconnect" );
    self endoncallback( &gone, #"death" );
    self thread watch( info.entity );
    self childthread watch( info );
    self util::freeze( 1 );
    info waittill( #"go" );
    result = self waittilltimeout( 5, #"go", #"stop" );
    self waittillmatch( { #type: 1 }, #"go" );
    wait 0.5;
    waitframe( 1 );
    waittillframeend();
    self notify( #"done", { #result: result._notify } );
}

function gone( notifyhash )
{
}

function watch( entity )
{
    run = &watch;
    other = &util::freeze;
    lazy = @util<scripts\core_common\util_shared.gsc>::freeze;
    self thread [[ run ]]( entity );
    self [[ other ]]( entity, 1 );
    [[ lazy ]]();
    name = #"origin";
    entity.( name ) = entity.( name ) + 1;
    entity.count++;
    entity.list[ 3 ] = entity.list.size;
    pixbeginevent( #"watch" );
    pixendevent();
    profilestart();
    profilestop();
}

function types( a, b )
{
    if ( a is undefined || a is not defined )
    {
        return a is array;
    }

    if ( a is true || b is false || b is not string )
    {
        return a === b;
    }

    if ( a is function )
    {
        return a !== b;
    }

    fallback = a ?? b;
    deep = a?.field?.other;

    return fallback == deep;
}

function debug()
{
    /#
        println( "debug" );
        iprintln( "debug" + 1 );
        assert( isdefined( level ), "level" );
        level.debug = "text";
    #/
}

function globals()
{
    level.a = game.b;
    game.b = world.c;
    world.c = anim.d;
    mission.d = level.a;
    level thread debug();
}
