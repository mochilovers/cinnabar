// gsc-tool main reads a `[` that begins an expression as an array, and `[[ f ]]` with a `(` after as a pointer call

f( a )
{
    return a;
}

g()
{
}

main()
{
    a = f( [ [ 1 ], [ 2 ] ] );
    b = f( [ [ level.o[0] ], [ 1 ], [ 2, 3 ] ] );
    c = [[ level.p ]]( 1 );
    d = [ [ level.p ] ]( 2 ).size;
    e = [[ ::g ]]();
    h = [ 1, [ 2 ] ];
    i = [ [ [ 1 ] ] ];
    [[ level.p ]]( 3 );
    self [[ level.p ]]( 4 );
}
