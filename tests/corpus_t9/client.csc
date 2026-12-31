#using scripts\core_common\clientfield_shared;

#namespace cinnabar_client;

class cinnabar_state
{
}

function make()
{
    level.state = new cinnabar_state();

    return level.state;
}

function autoexec main( localclientnum )
{
#ifdef _CSC
    level.client = 1;
#else
    level.client = 0;
#endif
    clientfield::register( "toplayer", "cinnabar", 1, 1, "int", &changed, 0, 0 );
}

function changed( localclientnum, oldval, newval )
{
    [[ level.state ]]->run( localclientnum, newval );
}
