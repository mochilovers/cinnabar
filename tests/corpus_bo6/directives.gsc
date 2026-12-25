#namespace up;
#insert inc.gsh
#define LEVEL 3
#static_assert(LEVEL > 2, "level too low");
#static_assert(1);
#ifdef _JUP
#ifdef NOT_DEFINED
x_hidden() {}
#else
x_shown() { return constexpr(2 * 3 + 1); }
#endif
#else
#ifdef NOT_DEFINED
y_a() {}
#else
y_b() {}
#endif
#endif
f() { a = constexpr(LEVEL * 2); b = FROM_INSERT; return a + b + f_inserted(); }
#ifdef _GSC
#ifdef _SUPPORTS_GCSC
a() { return 1; }
#else
b() { return 2; }
#endif
#endif
