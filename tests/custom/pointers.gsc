main()
{
    f = ::mymod_print;
    m = ::mymod_heal;
    level.func = ::mymod_tell;
    x = [[ f ]]( 1 );
    level.player [[ m ]]( x );
    [[ level.func ]]( ::mymod_hurt );
}
