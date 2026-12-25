// where gsc-tool main puts each expression and statement, one function each

#using_animtree( "multiplayer" );

place_1( a, b, c )
{
    d = a ? 1 : 2;
}

place_2( a, b, c )
{
    d = a || b;
}

place_3( a, b, c )
{
    d = a && b && c;
}

place_4( a, b, c )
{
    d = a | b ^ c & a;
}

place_5( a, b, c )
{
    d = a == b;
}

place_6( a, b, c )
{
    d = a != b;
}

place_7( a, b, c )
{
    d = a < b;
}

place_8( a, b, c )
{
    d = a <= b;
}

place_9( a, b, c )
{
    d = a > b;
}

place_10( a, b, c )
{
    d = a >= b;
}

place_11( a, b, c )
{
    d = a << b;
}

place_12( a, b, c )
{
    d = a >> b;
}

place_13( a, b, c )
{
    d = a + b - c;
}

place_14( a, b, c )
{
    d = a * b / c % a;
}

place_15( a, b, c )
{
    d = ~a;
}

place_16( a, b, c )
{
    d = !a;
}

place_17( a, b, c )
{
    d = -a;
}

place_18( a, b, c )
{
    d = -( a );
}

place_19( a, b, c )
{
    d = -a.b;
}

place_20( a, b, c )
{
    d = -a[0];
}

place_21( a, b, c )
{
    d = -1;
}

place_22( a, b, c )
{
    d = -1.5;
}

place_23( a, b, c )
{
    d = - 1;
}

place_24( a, b, c )
{
    d = ( a );
}

place_25( a, b, c )
{
    d = ( a, b, 1 );
}

place_26( a, b, c )
{
    d = ( 1, 2, 3 );
}

place_27( a, b, c )
{
    d = a.size;
}

place_28( a, b, c )
{
    d = a.b.size;
}

place_29( a, b, c )
{
    d = a[0].b;
}

place_30( a, b, c )
{
    d = a.b[0];
}

place_31( a, b, c )
{
    d = a[0][1];
}

place_32( a, b, c )
{
    d = [];
}

place_33( a, b, c )
{
    d = [ 1, 2 ];
}

place_34( a, b, c )
{
    d = [[ a ]]();
}

place_35( a, b, c )
{
    d = isdefined( a );
}

place_36( a, b, c )
{
    d = ::foo;
}

place_37( a, b, c )
{
    d = %idle;
}

place_38( a, b, c )
{
    d = #animtree;
}

place_39( a, b, c )
{
    d = game["x"];
}

place_40( a, b, c )
{
    d = level.x;
}

place_41( a, b, c )
{
    d = anim.x;
}

place_42( a, b, c )
{
    d = self.x;
}

place_43( a, b, c )
{
    d = undefined;
}

place_44( a, b, c )
{
    d = "s";
}

place_45( a, b, c )
{
    d = &"s";
}

place_46( a, b, c )
{
    d = foo( a, b );
}

place_47( a, b, c )
{
    d = a foo( 1 );
}

place_48( a, b, c )
{
    d = a thread foo( 1 );
}

place_49( a, b, c )
{
    d = foo()[0];
}

place_50( a, b, c )
{
    d = foo().x;
}

place_51( a, b, c )
{
    d = ( a ).x;
}

place_52( a, b, c )
{
    d = ( a )[0];
}

place_53( a, b, c )
{
    d = ( a, b, c )[0];
}

place_54( a, b, c )
{
    d = level.foo[0].bar;
}

place_55( a, b, c )
{
    d = a[b][c];
}

place_56( a, b, c )
{
    d = foo().size;
}

place_57( a, b, c )
{
    a[0] foo();
}

place_58( a, b, c )
{
    a [[ b ]]();
}

place_59( a, b, c )
{
    d = self [[ b ]]( 1 );
}

place_60( a, b, c )
{
    thread foo();
}

place_61( a, b, c )
{
    self thread foo();
}

place_62( a, b, c )
{
    childthread foo();
}

place_63( a, b, c )
{
    self childthread foo();
}

place_64( a, b, c )
{
    [[ a ]]();
}

place_65( a, b, c )
{
    thread [[ a ]]( 1 );
}

place_66( a, b, c )
{
    self thread [[ a ]]( 1, 2 );
}

place_67( a, b, c )
{
    level.f = ::foo;
}

place_68( a, b, c )
{
    d = a.b.c.d;
}

place_69( a, b, c )
{
    d = a[0][1][2];
}

place_70( a, b, c )
{
    d = a.size + 1;
}

place_71( a, b, c )
{
    d = ( a + b ) * c;
}

place_72( a, b, c )
{
    d = a + ( b * c );
}

place_73( a, b, c )
{
    d = !( a && b );
}

place_74( a, b, c )
{
    d = a ? b ? 1 : 2 : 3;
}

place_75( a, b, c )
{
    d = level.x ? level.y : level.z;
}

place_76( a, b, c )
{
    d = a[a.size - 1];
}

place_77( a, b, c )
{
    d = foo( a, b ) + foo( b, a );
}

place_78( a, b, c )
{
    d = self.origin + ( 0, 0, 10 );
}

place_79( a, b, c )
{
    d = ( a.x, a.y, 0 );
}

place_80( a, b, c )
{
    d = isdefined( a ) && isdefined( b );
}

place_81( a, b, c )
{
    d = foo( ( 1, 2, 3 ), -1 );
}

place_82( a, b, c )
{
    d = level.list[level.list.size];
}

place_83( a, b, c )
{
    d = a + -1;
}

place_84( a, b, c )
{
    d = a - -b;
}

place_85( a, b, c )
{
    d = -( 1 + a );
}

place_86( a, b, c )
{
    d = ~( a | b );
}

place_87( a, b, c )
{
    d = foo( a ).x.size;
}

place_88( a, b, c )
{
    d = a[0].size;
}

place_89( a, b, c )
{
    d = a.b[0].c[1];
}

place_90( a, b, c )
{
    d = game["a"]["b"];
}

place_91( a, b, c )
{
    d = level.a["b"];
}

place_92( a, b, c )
{
    d = foo( [] );
}

place_93( a, b, c )
{
    d = [ a, [ b ] ];
}

place_94( a, b, c )
{
    a = 1;
}

place_95( a, b, c )
{
    a += 1;
}

place_96( a, b, c )
{
    a -= b;
}

place_97( a, b, c )
{
    a++;
}

place_98( a, b, c )
{
    a--;
}

place_99( a, b, c )
{
    a.b = 1;
}

place_100( a, b, c )
{
    a.b += 1;
}

place_101( a, b, c )
{
    a.b++;
}

place_102( a, b, c )
{
    a[0] = 1;
}

place_103( a, b, c )
{
    a[0] += 2;
}

place_104( a, b, c )
{
    a[0]++;
}

place_105( a, b, c )
{
    a.b[0] = 1;
}

place_106( a, b, c )
{
    a[0].b = 1;
}

place_107( a, b, c )
{
    level.x = 1;
}

place_108( a, b, c )
{
    level.x++;
}

place_109( a, b, c )
{
    self.x = a;
}

place_110( a, b, c )
{
    anim.x = 1;
}

place_111( a, b, c )
{
    game["x"] = 1;
}

place_112( a, b, c )
{
    level.a[0] = 1;
}

place_113( a, b, c )
{
    d[0] = 1;
}

place_114( a, b, c )
{
    d[0][1] = 3;
}

place_115( a, b, c )
{
    a = undefined;
}

place_116( a, b, c )
{
    a.b = undefined;
}

place_117( a, b, c )
{
    a[0] = undefined;
}

place_118( a, b, c )
{
    level.x = undefined;
}

place_119( a, b, c )
{
    self endon( "x" );
}

place_120( a, b, c )
{
    self notify( "x" );
}

place_121( a, b, c )
{
    self notify( "x", 1, 2 );
}

place_122( a, b, c )
{
    level notify( "x", a );
}

place_123( a, b, c )
{
    self waittill( "x" );
}

place_124( a, b, c )
{
    self waittill( "x", d, e );
}

place_125( a, b, c )
{
    self waittillmatch( "x", "y" );
}

place_126( a, b, c )
{
    waittillframeend;
}

place_127( a, b, c )
{
    wait 1;
}

place_128( a, b, c )
{
    wait( 1 );
}

place_129( a, b, c )
{
    wait 0.05;
}

place_130( a, b, c )
{
    wait a;
}

place_131( a, b, c )
{
    if ( a )
        b = 1;
}

place_132( a, b, c )
{
    if ( a )
        b = 1;
    else
        b = 2;
}

place_133( a, b, c )
{
    if ( a )
    {
        b = 1;
    }
    else if ( b )
    {
        b = 2;
    }
    else
    {
        b = 3;
    }
}

place_134( a, b, c )
{
    while ( a )
        wait 1;
}

place_135( a, b, c )
{
    while ( 1 )
        wait 1;
}

place_136( a, b, c )
{
    while ( true )
        wait 1;
}

place_137( a, b, c )
{
    for ( i = 0; i < 3; i++ )
        wait 1;
}

place_138( a, b, c )
{
    for ( ;; )
        wait 1;
}

place_139( a, b, c )
{
    for ( i = 0;; i++ )
        wait 1;
}

place_140( a, b, c )
{
    for ( ; a; )
        wait 1;
}

place_141( a, b, c )
{
    foreach ( d in a )
        wait 1;
}

place_142( a, b, c )
{
    foreach ( k, v in a )
        wait 1;
}

place_143( a, b, c )
{
    switch ( a )
    {
        case 1:
            break;
        case "x":
            b = 1;
            break;
        default:
            break;
    }
}

place_144( a, b, c )
{
    while ( a )
    {
        if ( b )
            break;

        if ( c )
            continue;

        wait 1;
    }
}

place_145( a, b, c )
{
    return;
}

place_146( a, b, c )
{
    return a;
}

place_147( a, b, c )
{
    return a + 1;
}

place_148( a, b, c )
{
    foo( a, b );
}

place_149( a, b, c )
{
    self foo( a );
}

place_150( a, b, c )
{
    level.x foo();
}

place_151( a, b, c )
{
    a.b foo();
}

place_152( a, b, c )
{
    a[0] foo();
}

place_153( a, b, c )
{
    foo( a )
        ;
}

place_154( a, b, c )
{
    breakpoint;
}

place_155( a, b, c )
{
    prof_begin( "x" );
}

place_156( a, b, c )
{
    prof_end( "x" );
}

place_157( a, b, c )
{
    assert( a );
}

place_158( a, b, c )
{
    assertex( a, "x" );
}

place_159( a, b, c )
{
    assertmsg( "x" );
}

place_160( a, b, c )
{
    /# a = 1; #/
}

place_161( a, b, c )
{
    /#
        a = 1;
    #/
}

place_162( a, b, c )
{
    do
    {
        wait 1;
    } while ( a );
}

place_163( a, b, c )
{
    {
        a = 1;
    }
}

place_164( a, b, c )
{
    ;
}

place_165( a, b, c )
{
    thread foo
        ( a );
}

place_166( a, b, c )
{
    a = foo
        ( 1 );
}

place_167( a, b, c )
{
    a.b
        .c = 1;
}

place_168( a, b, c )
{
    a = level
        .x;
}

foo( x, y )
{
    return x;
}

bar()
{
    return 1;
}
