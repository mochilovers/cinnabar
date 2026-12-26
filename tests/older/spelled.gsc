#define SPELL( x ) #x

f()
{
}

main( a, b )
{
    c = SPELL( a[1] );
    c = SPELL( { a[ b ] } );
    c = SPELL( self childthread f() );
    c = SPELL( "hi" );
    c = SPELL( &"hi" "a\n\"q\"\\\t" );
    c = SPELL( 1.5 + maps\mp\x::f );
    c = SPELL( [[ a ]]() );
    c = SPELL( );
    c = SPELL( a +=b );
}
