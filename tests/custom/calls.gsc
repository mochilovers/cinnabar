main()
{
    x = mymod_print( "hello", 1 );
    level.player mymod_heal( x );
    MyMod_Tell( mymod_print(), level.player mymod_hurt( 1, 2, 3 ) );
    self MYMOD_HURT();
    if ( mymod_print( x ) && !self mymod_heal( 5 ) )
        return mymod_tell( [ x, 2 ] );
    level.said[ mymod_print( 2 ) ] = self mymod_heal( 1 );
}
